use crate::core::app::App;
use ratatui::{
  layout::{Alignment, Constraint, Direction, Layout, Rect},
  style::{Modifier, Style},
  text::{Line, Span},
  widgets::{Block, BorderType, Borders, Clear, Paragraph},
  Frame,
};

pub const SAVE_MENU_ITEMS: [&str; 4] = [
  "Save playing track",
  "Save playing album",
  "Save highlighted track",
  "Save highlighted album",
];

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
  let w = width.min(area.width.saturating_sub(2));
  let h = height.min(area.height.saturating_sub(2));
  let x = area.x + area.width.saturating_sub(w) / 2;
  let y = area.y + area.height.saturating_sub(h) / 2;
  Rect::new(x, y, w, h)
}

pub fn draw_save_menu_modal(f: &mut Frame<'_>, app: &App) {
  if !app.view.save_menu_visible {
    return;
  }
  let area = centered_rect(36, 8, f.area());
  f.render_widget(Clear, area);

  let theme = &app.user_config.theme;
  let selected = app.view.save_menu_index.min(SAVE_MENU_ITEMS.len() - 1);

  let mut lines = Vec::with_capacity(SAVE_MENU_ITEMS.len() + 1);
  for (i, label) in SAVE_MENU_ITEMS.iter().enumerate() {
    let is_sel = i == selected;
    let marker = if is_sel { "▶ " } else { "  " };
    let num = format!("{}. ", i + 1);
    let style = if is_sel {
      Style::default()
        .fg(theme.selected.into())
        .add_modifier(Modifier::BOLD)
    } else {
      Style::default().fg(theme.text.into())
    };
    lines.push(Line::from(vec![
      Span::styled(marker, style),
      Span::styled(num, Style::default().fg(theme.inactive.into())),
      Span::styled(*label, style),
    ]));
  }

  let block = Block::default()
    .borders(Borders::ALL)
    .border_type(BorderType::Rounded)
    .border_style(Style::default().fg(theme.selected.into()))
    .style(Style::default().fg(theme.text.into()).bg(theme.background.into()))
    .title(Span::styled(
      " Save to Library ",
      Style::default()
        .fg(theme.selected.into())
        .add_modifier(Modifier::BOLD),
    ));

  let inner = block.inner(area);
  f.render_widget(block, area);
  let rows = Layout::default()
    .direction(Direction::Vertical)
    .constraints([Constraint::Min(1)])
    .margin(1)
    .split(inner);
  f.render_widget(Paragraph::new(lines).alignment(Alignment::Left), rows[0]);
}
