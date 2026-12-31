//! What clients can do with a node. Each request is posted: nothing here enters the application.

use windows::{
    Win32::{
        Foundation::E_INVALIDARG,
        UI::Accessibility::{
            IInvokeProvider_Impl, IRangeValueProvider_Impl, IRawElementProviderSimple,
            ISelectionItemProvider_Impl, IToggleProvider_Impl, IValueProvider_Impl, ToggleState,
            ToggleState_Off, ToggleState_On, UIA_E_INVALIDOPERATION, UIA_InvokePatternId as INVOKE,
            UIA_PATTERN_ID, UIA_RangeValuePatternId as RANGE_VALUE,
            UIA_SelectionItemPatternId as SELECTION_ITEM, UIA_TogglePatternId as TOGGLE,
            UIA_ValuePatternId as VALUE,
        },
    },
    core::{BOOL, BSTR, Error, PCWSTR, Result},
};

use super::{
    inbox::{Assist, post, post_text},
    node::{FieldText, Role},
    provider::NodeProvider_Impl,
    served::failure,
};

const WHOLE: f64 = 100.0;
const SMALL_STEP: f64 = 1.0;
const LARGE_STEP: f64 = 10.0;

pub(super) const fn has_pattern(role: &Role, pattern: UIA_PATTERN_ID) -> bool {
    match pattern {
        INVOKE => {
            matches!(role, Role::Button | Role::MenuItem | Role::Choice { .. })
        }
        TOGGLE => matches!(role, Role::Toggle { .. }),
        SELECTION_ITEM => matches!(role, Role::Choice { .. }),
        RANGE_VALUE => matches!(role, Role::Slider { .. }),
        VALUE => matches!(role, Role::Slider { .. } | Role::Field(_)),
        _ => false,
    }
}

/// Clients read a slider from 0 to 100.
pub(super) fn to_percent(value: f32) -> f64 {
    f64::from(value) * WHOLE
}

impl NodeProvider_Impl {
    fn click(&self) -> Result<()> {
        self.served.check_usable(self.id)?;
        post(self.served.window(), Assist::Use(self.id))
    }

    /// Reads the role; a role without this value means that the node has changed meanwhile.
    fn value_of<T>(&self, read: impl FnOnce(&Role) -> Option<T>) -> Result<T> {
        self.served
            .read_node(self.id, |node| read(&node.role))?
            .ok_or_else(|| failure(UIA_E_INVALIDOPERATION))
    }
}

impl IInvokeProvider_Impl for NodeProvider_Impl {
    fn Invoke(&self) -> Result<()> {
        self.click()
    }
}

impl IToggleProvider_Impl for NodeProvider_Impl {
    fn Toggle(&self) -> Result<()> {
        self.click()
    }

    fn ToggleState(&self) -> Result<ToggleState> {
        self.value_of(|role| match role {
            Role::Toggle { is_on: true } => Some(ToggleState_On),
            Role::Toggle { is_on: false } => Some(ToggleState_Off),
            _ => None,
        })
    }
}

impl ISelectionItemProvider_Impl for NodeProvider_Impl {
    fn Select(&self) -> Result<()> {
        self.click()
    }

    /// Only one row can be selected.
    fn AddToSelection(&self) -> Result<()> {
        self.click()
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        Err(failure(UIA_E_INVALIDOPERATION))
    }

    fn IsSelected(&self) -> Result<BOOL> {
        self.value_of(|role| match role {
            Role::Choice { is_selected } => Some((*is_selected).into()),
            _ => None,
        })
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Err(Error::empty())
    }
}

impl IRangeValueProvider_Impl for NodeProvider_Impl {
    fn SetValue(&self, value: f64) -> Result<()> {
        self.served.check_usable(self.id)?;
        if !(0.0..=WHOLE).contains(&value) {
            return Err(E_INVALIDARG.into());
        }
        post(self.served.window(), Assist::Set(self.id, value / WHOLE))
    }

    fn Value(&self) -> Result<f64> {
        self.value_of(|role| match role {
            Role::Slider { value, .. } => Some(to_percent(*value)),
            _ => None,
        })
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }

    fn Maximum(&self) -> Result<f64> {
        Ok(WHOLE)
    }

    fn Minimum(&self) -> Result<f64> {
        Ok(0.0)
    }

    fn LargeChange(&self) -> Result<f64> {
        Ok(LARGE_STEP)
    }

    fn SmallChange(&self) -> Result<f64> {
        Ok(SMALL_STEP)
    }
}

impl IValueProvider_Impl for NodeProvider_Impl {
    fn SetValue(&self, value: &PCWSTR) -> Result<()> {
        self.served.check_usable(self.id)?;
        if !self.value_of(|role| Some(matches!(role, Role::Field(_))))? {
            return Err(failure(UIA_E_INVALIDOPERATION));
        }
        if value.is_null() {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: Windows passes a null-terminated text that lives until this method returns.
        let text = unsafe { value.to_string() }.map_err(|_| Error::from(E_INVALIDARG))?;
        post_text(self.served.window(), self.id, &text)
    }

    fn Value(&self) -> Result<BSTR> {
        self.value_of(|role| match role {
            Role::Slider { words, .. } => Some(BSTR::from(words)),
            Role::Field(FieldText::Line(text) | FieldText::Paragraphs(text)) => {
                Some(BSTR::from(text))
            }
            Role::Field(FieldText::Masked) => Some(BSTR::new()),
            _ => None,
        })
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        let is_slider = self.value_of(|role| Some(matches!(role, Role::Slider { .. })))?;
        Ok(is_slider.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_offers_only_what_its_role_can_do() {
        let button = Role::Button;
        assert!(has_pattern(&button, INVOKE));
        assert!(!has_pattern(&button, TOGGLE));
        let masked = Role::Field(FieldText::Masked);
        assert!(has_pattern(&masked, VALUE));
        assert!(!has_pattern(&Role::Text, INVOKE));
    }
}
