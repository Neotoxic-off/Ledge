//! The COM objects that clients walk through: the surface, then its nodes.

use std::{ptr, sync::Arc};

use windows::{
    Win32::{
        Foundation::E_OUTOFMEMORY,
        System::{
            Com::SAFEARRAY,
            Ole::{SafeArrayCreateVector, SafeArrayPutElement},
            Variant::{VARIANT, VT_I4},
        },
        UI::Accessibility::{
            IInvokeProvider, IRangeValueProvider, IRawElementProviderFragment,
            IRawElementProviderFragment_Impl, IRawElementProviderFragmentRoot,
            IRawElementProviderFragmentRoot_Impl, IRawElementProviderSimple,
            IRawElementProviderSimple_Impl, ISelectionItemProvider, IToggleProvider,
            IValueProvider, NavigateDirection, NavigateDirection_FirstChild as FIRST_CHILD,
            NavigateDirection_LastChild as LAST_CHILD,
            NavigateDirection_NextSibling as NEXT_SIBLING, NavigateDirection_Parent as PARENT,
            NavigateDirection_PreviousSibling as PREVIOUS_SIBLING, ProviderOptions,
            ProviderOptions_ServerSideProvider, UIA_AutomationIdPropertyId as AUTOMATION_ID,
            UIA_ButtonControlTypeId, UIA_CONTROLTYPE_ID, UIA_ControlTypePropertyId as CONTROL_TYPE,
            UIA_EditControlTypeId, UIA_HasKeyboardFocusPropertyId,
            UIA_IsDialogPropertyId as IS_DIALOG, UIA_IsEnabledPropertyId as IS_ENABLED,
            UIA_IsKeyboardFocusablePropertyId as IS_FOCUSABLE,
            UIA_IsOffscreenPropertyId as IS_OFFSCREEN, UIA_IsPasswordPropertyId as IS_PASSWORD,
            UIA_ListControlTypeId, UIA_ListItemControlTypeId, UIA_MenuControlTypeId,
            UIA_MenuItemControlTypeId, UIA_NamePropertyId as NAME, UIA_PATTERN_ID, UIA_PROPERTY_ID,
            UIA_PaneControlTypeId, UIA_SliderControlTypeId, UIA_TextControlTypeId,
            UIA_ToolBarControlTypeId, UIA_WindowControlTypeId, UiaAppendRuntimeId,
            UiaHostProviderFromHwnd, UiaRect,
        },
    },
    core::{Error, IUnknown, Result, implement_decl},
};

use super::{
    inbox::{Assist, post},
    node::{FieldText, Frame, Node, NodeId, Role, Tree},
    patterns::has_pattern,
    served::Served,
};

/// The surface. Windows adds what it knows of the window, such as its title.
pub(super) struct RootProvider(pub(super) Arc<Served>);

implement_decl! {
    impl RootProvider as pub(super) RootProvider_Impl: [
        IRawElementProviderSimple,
        IRawElementProviderFragment,
        IRawElementProviderFragmentRoot,
    ]
}

/// One node. It keeps only the number: the rest is read when a client asks, so that a node that
/// has left the surface answers with an error and never with old values.
pub(super) struct NodeProvider {
    pub(super) served: Arc<Served>,
    pub(super) id: NodeId,
}

implement_decl! {
    impl NodeProvider as pub(super) NodeProvider_Impl: [
        IRawElementProviderSimple,
        IRawElementProviderFragment,
        IInvokeProvider,
        IToggleProvider,
        ISelectionItemProvider,
        IRangeValueProvider,
        IValueProvider,
    ]
}

impl NodeProvider {
    pub(super) fn simple(served: &Arc<Served>, id: NodeId) -> IRawElementProviderSimple {
        Self {
            served: Arc::clone(served),
            id,
        }
        .into()
    }

    /// The node that `choose` finds, or the null that UI Automation expects for none.
    fn found(
        served: &Arc<Served>,
        choose: impl FnOnce(&Tree) -> Option<NodeId>,
    ) -> Result<IRawElementProviderFragment> {
        let id = served.read(choose)?.ok_or_else(Error::empty)?;
        Ok(Self {
            served: Arc::clone(served),
            id,
        }
        .into())
    }
}

impl IRawElementProviderSimple_Impl for RootProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        // Without UseComThreading, Windows calls from its own threads: the nodes are locked, and
        // the UI thread is never waited for.
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, _pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        Err(Error::empty())
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let frame = self.0.read(|tree| tree.frame)?;
        Ok(match property {
            CONTROL_TYPE => frame_type(frame).0.into(),
            IS_DIALOG => (frame == Frame::Dialog).into(),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        // SAFETY: a closed window only makes the call fail.
        unsafe { UiaHostProviderFromHwnd(self.0.window()) }
    }
}

impl IRawElementProviderFragment_Impl for RootProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        NodeProvider::found(&self.0, |tree| {
            let node = match direction {
                FIRST_CHILD => tree.nodes.first(),
                LAST_CHILD => tree.nodes.last(),
                _ => None,
            };
            node.map(|node| node.id)
        })
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // Windows numbers the window itself.
        Err(Error::empty())
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let place = self.0.place()?;
        Ok(UiaRect {
            left: f64::from(place.left),
            top: f64::from(place.top),
            width: f64::from(place.right - place.left),
            height: f64::from(place.bottom - place.top),
        })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Err(Error::empty())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(RootProvider(Arc::clone(&self.0)).into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for RootProvider_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let place = self.0.place()?;
        NodeProvider::found(&self.0, |tree| {
            tree.node_at(x - f64::from(place.left), y - f64::from(place.top))
                .map(|node| node.id)
        })
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        NodeProvider::found(&self.0, |tree| tree.focus)
    }
}

impl IRawElementProviderSimple_Impl for NodeProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        let is_offered = self
            .served
            .read_node(self.id, |node| has_pattern(&node.role, pattern))?;
        if is_offered {
            Ok(NodeProvider::simple(&self.served, self.id).into())
        } else {
            Err(Error::empty())
        }
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        if property == UIA_HasKeyboardFocusPropertyId {
            let focus = self.served.read(|tree| tree.focus)?;
            return Ok((focus == Some(self.id)).into());
        }
        self.served
            .read_node(self.id, |node| property_of(node, property))
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        Err(Error::empty())
    }
}

impl IRawElementProviderFragment_Impl for NodeProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let step = match direction {
            PARENT => return Ok(RootProvider(Arc::clone(&self.served)).into()),
            NEXT_SIBLING => 1,
            PREVIOUS_SIBLING => -1,
            _ => return Err(Error::empty()),
        };
        NodeProvider::found(&self.served, |tree| {
            tree.neighbour(self.id, step).map(|node| node.id)
        })
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        runtime_id(self.id)
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let area = self.served.read_node(self.id, |node| node.area)?;
        let place = self.served.place()?;
        Ok(UiaRect {
            left: f64::from(place.left) + f64::from(area.x),
            top: f64::from(place.top) + f64::from(area.y),
            width: f64::from(area.width),
            height: f64::from(area.height),
        })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Err(Error::empty())
    }

    fn SetFocus(&self) -> Result<()> {
        self.served.check_usable(self.id)?;
        post(self.served.window(), Assist::Focus(self.id))
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(RootProvider(Arc::clone(&self.served)).into())
    }
}

/// Windows starts the number with the one of the window.
fn runtime_id(id: NodeId) -> Result<*mut SAFEARRAY> {
    // SAFETY: takes no pointer.
    let array = unsafe { SafeArrayCreateVector(VT_I4, 0, 2) };
    if array.is_null() {
        return Err(E_OUTOFMEMORY.into());
    }
    for (index, part) in (0_i32..).zip([UiaAppendRuntimeId, id.0]) {
        let part = part.cast_signed();
        // SAFETY: the array holds two numbers of this type; both pointers outlive the call.
        unsafe { SafeArrayPutElement(array, &raw const index, ptr::from_ref(&part).cast()) }?;
    }
    Ok(array)
}

fn property_of(node: &Node, property: UIA_PROPERTY_ID) -> VARIANT {
    match property {
        CONTROL_TYPE => node_type(&node.role).0.into(),
        NAME => node.name.as_str().into(),
        AUTOMATION_ID => node.id.0.to_string().as_str().into(),
        IS_ENABLED => node.is_enabled.into(),
        IS_FOCUSABLE => (node.role != Role::Text).into(),
        IS_OFFSCREEN => (node.area.height == 0).into(),
        IS_PASSWORD => (node.role == Role::Field(FieldText::Masked)).into(),
        _ => VARIANT::default(),
    }
}

const fn node_type(role: &Role) -> UIA_CONTROLTYPE_ID {
    match role {
        Role::Text => UIA_TextControlTypeId,
        // Windows shows its own switches as buttons that can be toggled.
        Role::Button | Role::Toggle { .. } => UIA_ButtonControlTypeId,
        Role::MenuItem => UIA_MenuItemControlTypeId,
        Role::Choice { .. } => UIA_ListItemControlTypeId,
        Role::Slider { .. } => UIA_SliderControlTypeId,
        Role::Field(_) => UIA_EditControlTypeId,
    }
}

const fn frame_type(frame: Frame) -> UIA_CONTROLTYPE_ID {
    match frame {
        Frame::Dialog => UIA_WindowControlTypeId,
        Frame::Bar => UIA_ToolBarControlTypeId,
        Frame::Menu => UIA_MenuControlTypeId,
        Frame::List => UIA_ListControlTypeId,
        Frame::Notice => UIA_PaneControlTypeId,
    }
}
