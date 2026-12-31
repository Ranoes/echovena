use crate::core::app::{ActiveBlock, ActivityCategory, ActivityLogFilter, ActivityStatus, App};
use crate::tui::theme::ThemeExt;
use ratatui::{
  layout::{Constraint, Layout, Rect},
  style::{Modifier, Style},
  text::{Line, Span},
  widgets::{Block, BorderType, Borders, Paragraph},
  Frame,
};

pub fn draw_activity_log(f: &mut Frame<'_>, app: &App, area: Rect) {
  let theme = &app.user_config.theme;
  let current = app.get_current_route();
  let is_focused = current.active_block == ActiveBlock::ActivityLog;
  let border_color = if is_focused {
    theme.selected
  } else {
    theme.inactive
  };

  let [header_area, list_area] =
    area.layout(&Layout::vertical([Constraint::Length(3), Constraint::Min(3)]));

  let filter = app.view.activity_log_filter;
  let tab = |f_mode: ActivityLogFilter, label: &'static str| {
    if filter == f_mode {
      Span::styled(
        format!(" ● [{label}] "),
        Style::default()
          .fg(theme.selected.into())
          .add_modifier(Modifier::BOLD),
      )
    } else {
      Span::styled(
        format!(" ○ {label} "),
        Style::default().fg(theme.inactive.into()),
      )
    }
  };

  let header = Paragraph::new(Line::from(vec![
    tab(ActivityLogFilter::All, "1 All"),
    Span::styled("·", Style::default().fg(theme.inactive.into())),
    tab(ActivityLogFilter::Downloads, "2 Downloads & Save"),
    Span::styled("·", Style::default().fg(theme.inactive.into())),
    tab(ActivityLogFilter::Playback, "3 Playback"),
    Span::styled("·", Style::default().fg(theme.inactive.into())),
    tab(ActivityLogFilter::Errors, "4 Errors"),
  ]))
  .style(theme.base_style())
  .block(
    Block::default()
      .borders(Borders::ALL)
      .border_type(BorderType::Rounded)
      .border_style(Style::default().fg(border_color.into()))
      .title(Span::styled(
        " Activity Log ",
        Style::default()
          .fg(theme.header.into())
          .add_modifier(Modifier::BOLD),
      )),
  );
  f.render_widget(header, header_area);

  let entries: Vec<_> = app
    .activity_log()
    .iter()
    .filter(|e| match filter {
      ActivityLogFilter::All => true,
      ActivityLogFilter::Downloads => matches!(
        e.category,
        ActivityCategory::Download | ActivityCategory::Save | ActivityCategory::Sync
      ),
      ActivityLogFilter::Playback => e.category == ActivityCategory::Playback,
      ActivityLogFilter::Errors => {
        e.category == ActivityCategory::Error || e.status == ActivityStatus::Failed
      }
    })
    .collect();

  let inner_h = list_area.height.saturating_sub(2) as usize;
  let scroll = app
    .view
    .activity_log_scroll
    .min(entries.len().saturating_sub(inner_h));

  let lines: Vec<Line> = if entries.is_empty() {
    vec![
      Line::from(""),
      Line::from(Span::styled(
        "  No activity yet",
        Style::default().fg(theme.inactive.into()),
      )),
    ]
  } else {
    entries
      .into_iter()
      .skip(scroll)
      .take(inner_h)
      .map(|e| {
        let st_color = match e.status {
          ActivityStatus::InProgress => theme.hint.into(),
          ActivityStatus::Done => theme.selected.into(),
          ActivityStatus::Failed => theme.error_text.into(),
          ActivityStatus::Info => theme.inactive.into(),
        };
        Line::from(vec![
          Span::styled(
            format!(" {} ", e.timestamp),
            Style::default().fg(theme.inactive.into()),
          ),
          Span::styled(format!("{} ", e.status.symbol()), Style::default().fg(st_color)),
          Span::styled(
            format!("[{:5}] ", e.category.label()),
            Style::default().fg(st_color).add_modifier(Modifier::BOLD),
          ),
          Span::styled(e.message.as_str(), Style::default().fg(theme.text.into())),
        ])
      })
      .collect()
  };

  let list = Paragraph::new(lines).style(theme.base_style()).block(
    Block::default()
      .borders(Borders::ALL)
      .border_type(BorderType::Rounded)
      .border_style(Style::default().fg(border_color.into())),
  );
  f.render_widget(list, list_area);
}
