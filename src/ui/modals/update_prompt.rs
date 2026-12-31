use crate::core::app::App;
use ratatui::{
  layout::{Alignment, Constraint, Direction, Layout, Rect},
  style::{Modifier, Style},
  text::{Line, Span},
  widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
  Frame,
};

fn centered_rect(max_width: u16, max_height: u16, area: Rect) -> Rect {
  let w = max_width.min(area.width.saturating_sub(2)).max(24.min(area.width));
  let h = max_height.min(area.height.saturating_sub(2)).max(10.min(area.height));
  let x = area.x + area.width.saturating_sub(w) / 2;
  let y = area.y + area.height.saturating_sub(h) / 2;
  Rect::new(x, y, w, h)
}

pub fn draw_update_prompt_modal(f: &mut Frame<'_>, app: &App) {
  let Some(prompt) = app.view.update_prompt.as_ref() else {
    return;
  };

  let area = centered_rect(68, 18, f.area());
  f.render_widget(Clear, area);

  let theme = &app.user_config.theme;
  let block = Block::default()
    .borders(Borders::ALL)
    .border_type(BorderType::Rounded)
    .border_style(Style::default().fg(theme.selected.into()))
    .style(Style::default().fg(theme.text.into()).bg(theme.background.into()))
    .title(Span::styled(
      format!(
        " Update Available · v{} → v{} ",
        prompt.current_version, prompt.latest_version
      ),
      Style::default()
        .fg(theme.selected.into())
        .add_modifier(Modifier::BOLD),
    ));

  let inner = block.inner(area);
  f.render_widget(block, area);

  let chunks = Layout::default()
    .direction(Direction::Vertical)
    .horizontal_margin(2)
    .vertical_margin(1)
    .constraints([
      Constraint::Length(1), // Source
      Constraint::Length(1), // Upgrade command
      Constraint::Length(1), // Spacer / divider
      Constraint::Length(1), // What's New header
      Constraint::Min(3),    // Release notes (scrollable)
      Constraint::Length(1), // Footer hints
    ])
    .split(inner);

  let source_line = Line::from(vec![
    Span::styled("Source: ", Style::default().fg(theme.inactive.into())),
    Span::styled(
      prompt.install_source.as_str(),
      Style::default().fg(theme.text.into()),
    ),
  ]);
  f.render_widget(Paragraph::new(source_line), chunks[0]);

  let mut cmd_spans = vec![
    Span::styled("Run: ", Style::default().fg(theme.inactive.into())),
    Span::styled(
      prompt.upgrade_command.as_str(),
      Style::default()
        .fg(theme.selected.into())
        .add_modifier(Modifier::BOLD),
    ),
  ];
  if prompt.copied {
    cmd_spans.push(Span::styled(
      "  [Copied]",
      Style::default()
        .fg(theme.hovered.into())
        .add_modifier(Modifier::BOLD),
    ));
  }
  f.render_widget(Paragraph::new(Line::from(cmd_spans)), chunks[1]);

  let divider = "─".repeat(chunks[2].width as usize);
  f.render_widget(
    Paragraph::new(Span::styled(divider, Style::default().fg(theme.inactive.into()))),
    chunks[2],
  );

  f.render_widget(
    Paragraph::new(Span::styled(
      "What's New",
      Style::default()
        .fg(theme.header.into())
        .add_modifier(Modifier::BOLD),
    )),
    chunks[3],
  );

  let note_lines: Vec<Line<'_>> = prompt
    .release_notes
    .iter()
    .map(|l| Line::from(Span::styled(l.as_str(), Style::default().fg(theme.text.into()))))
    .collect();
  f.render_widget(
    Paragraph::new(note_lines)
      .wrap(Wrap { trim: false })
      .scroll((prompt.scroll, 0)),
    chunks[4],
  );

  let footer = Line::from(Span::styled(
    format!(
      "c copy · j/k scroll · s skip v{} · Esc close",
      prompt.latest_version
    ),
    Style::default().fg(theme.hint.into()),
  ));
  f.render_widget(
    Paragraph::new(footer).alignment(Alignment::Center),
    chunks[5],
  );
}
