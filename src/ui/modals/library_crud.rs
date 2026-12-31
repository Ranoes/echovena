use crate::core::app::{App, LibraryCrudModal};
use ratatui::{
  layout::{Alignment, Constraint, Direction, Layout, Rect},
  style::{Modifier, Style},
  text::{Line, Span},
  widgets::{Block, BorderType, Borders, Clear, Paragraph},
  Frame,
};

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
  let w = width.min(area.width.saturating_sub(2));
  let h = height.min(area.height.saturating_sub(2));
  let x = area.x + area.width.saturating_sub(w) / 2;
  let y = area.y + area.height.saturating_sub(h) / 2;
  Rect::new(x, y, w, h)
}

pub fn draw_library_crud_modal(f: &mut Frame<'_>, app: &App) {
  let Some(modal) = app.view.library_crud_modal.as_ref() else {
    return;
  };
  let theme = &app.user_config.theme;
  let base = Style::default()
    .fg(theme.text.into())
    .bg(theme.background.into());
  let accent = Style::default()
    .fg(theme.selected.into())
    .add_modifier(Modifier::BOLD);
  let muted = Style::default().fg(theme.inactive.into());
  let err_style = Style::default()
    .fg(theme.error_text.into())
    .add_modifier(Modifier::BOLD);

  match modal {
    LibraryCrudModal::CreatePlaylist { input } => {
      let area = centered_rect(44, 5, f.area());
      f.render_widget(Clear, area);
      let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.selected.into()))
        .style(base)
        .title(Span::styled(" New Playlist ", accent));
      let inner = block.inner(area);
      f.render_widget(block, area);
      let line = Line::from(vec![
        Span::styled("  ", base),
        Span::styled(input.as_str(), base),
        Span::styled("▏", accent),
      ]);
      let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1)])
        .margin(1)
        .split(inner);
      f.render_widget(Paragraph::new(line), rows[0]);
    }
    LibraryCrudModal::Rename { kind, input, .. } => {
      let area = centered_rect(48, 5, f.area());
      f.render_widget(Clear, area);
      let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.selected.into()))
        .style(base)
        .title(Span::styled(format!(" Rename {kind} "), accent));
      let inner = block.inner(area);
      f.render_widget(block, area);
      let line = Line::from(vec![
        Span::styled("  ", base),
        Span::styled(input.as_str(), base),
        Span::styled("▏", accent),
      ]);
      let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1)])
        .margin(1)
        .split(inner);
      f.render_widget(Paragraph::new(line), rows[0]);
    }
    LibraryCrudModal::EditTrack {
      title,
      artist,
      album,
      field,
      ..
    } => {
      let area = centered_rect(56, 7, f.area());
      f.render_widget(Clear, area);
      let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.selected.into()))
        .style(base)
        .title(Span::styled(" Edit Track ", accent));
      let inner = block.inner(area);
      f.render_widget(block, area);
      let make_row = |idx: usize, label: &'static str, val: &str| {
        let active = *field == idx;
        let marker = if active { "▶ " } else { "  " };
        let lstyle = if active { accent } else { muted };
        let mut spans = vec![
          Span::styled(marker, lstyle),
          Span::styled(format!("{label:<7}"), lstyle),
          Span::styled(val.to_string(), base),
        ];
        if active {
          spans.push(Span::styled("▏", accent));
        }
        Line::from(spans)
      };
      let lines = vec![
        make_row(0, "Title", title),
        make_row(1, "Artist", artist),
        make_row(2, "Album", album),
      ];
      let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(3)])
        .margin(1)
        .split(inner);
      f.render_widget(Paragraph::new(lines), rows[0]);
    }
    LibraryCrudModal::ConfirmDelete { label, detail, .. } => {
      let area = centered_rect(50, 7, f.area());
      f.render_widget(Clear, area);
      let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.error_border.into()))
        .style(base)
        .title(Span::styled(" Delete ", err_style));
      let inner = block.inner(area);
      f.render_widget(block, area);
      let lines = vec![
        Line::from(Span::styled(label.as_str(), base)).alignment(Alignment::Center),
        Line::from(Span::styled(detail.as_str(), muted)).alignment(Alignment::Center),
        Line::from(vec![
          Span::styled("y", err_style),
          Span::styled(" Delete   ", muted),
          Span::styled("n", accent),
          Span::styled(" Cancel", muted),
        ])
        .alignment(Alignment::Center),
      ];
      let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(3)])
        .margin(1)
        .split(inner);
      f.render_widget(Paragraph::new(lines), rows[0]);
    }
  }
}
