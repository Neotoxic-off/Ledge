//! A long text in a scrolled area.

use ledge_win::{
    Result,
    canvas::{Align, Canvas, Color, Flow, Rect, TextStyle},
};

use super::{TextRole, Ui};

/// Long enough to have few blocks, short enough to draw only what is near the visible part.
const BLOCK_BYTES: usize = 1500;

pub struct Document {
    blocks: Vec<Block>,
    /// The width the heights were measured for.
    width: f32,
}

/// Some whole lines.
struct Block {
    text: String,
    height: f32,
}

impl Document {
    pub fn new(text: &str) -> Self {
        let mut blocks: Vec<Block> = Vec::new();
        for line in text.lines() {
            match blocks.last_mut() {
                Some(block) if block.text.len() < BLOCK_BYTES => {
                    block.text.push('\n');
                    block.text.push_str(line);
                }
                _ => blocks.push(Block {
                    text: line.to_owned(),
                    height: 0.0,
                }),
            }
        }
        Self { blocks, width: 0.0 }
    }

    /// The height of the whole text in this width.
    pub fn fit(&mut self, canvas: &Canvas, width: f32) -> Result<f32> {
        if (self.width - width).abs() > f32::EPSILON {
            for block in &mut self.blocks {
                block.height = canvas
                    .measure(&block.text, &style(Color::WHITE), width)?
                    .height;
            }
            self.width = width;
        }
        Ok(self.blocks.iter().map(|block| block.height).sum())
    }

    /// Draws the blocks that touch `visible`, in the area given by [`Ui::scrolled`].
    pub fn draw<A>(&self, ui: &Ui<'_, '_, A>, content: Rect, visible: Rect) -> Result<()> {
        let mut top = content.y;
        for block in &self.blocks {
            let area = Rect::new(content.x, top, content.width, block.height);
            top = area.bottom();
            if area.bottom() > visible.y && area.y < visible.bottom() {
                ui.canvas.text(&block.text, area, &style(ui.theme.text))?;
            }
        }
        Ok(())
    }
}

const fn style(color: Color) -> TextStyle {
    TextStyle {
        flow: Flow::Paragraph,
        ..TextRole::Label.style(color, Align::Left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_keep_every_line_in_order() {
        let text = (0..500).map(|line| line.to_string()).collect::<Vec<_>>();
        let document = Document::new(&text.join("\n"));
        assert!(document.blocks.len() > 1);
        let blocks: Vec<&str> = document.blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(blocks.join("\n"), text.join("\n"));
    }
}
