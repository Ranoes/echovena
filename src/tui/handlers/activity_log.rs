use super::common_key_events;
use crate::core::app::{ActivityLogFilter, App};
use crate::tui::event::Key;

pub fn handler(key: Key, app: &mut App) {
  match key {
    k if common_key_events::toward_sidebar_event(k, &app.user_config) => {
      common_key_events::focus_sidebar(app);
    }
    Key::Tab | Key::Char('l') | Key::Right => {
      app.view.activity_log_filter = app.view.activity_log_filter.next();
      app.view.activity_log_scroll = 0;
    }
    Key::Char('1') => {
      app.view.activity_log_filter = ActivityLogFilter::All;
      app.view.activity_log_scroll = 0;
    }
    Key::Char('2') => {
      app.view.activity_log_filter = ActivityLogFilter::Downloads;
      app.view.activity_log_scroll = 0;
    }
    Key::Char('3') => {
      app.view.activity_log_filter = ActivityLogFilter::Playback;
      app.view.activity_log_scroll = 0;
    }
    Key::Char('4') => {
      app.view.activity_log_filter = ActivityLogFilter::Errors;
      app.view.activity_log_scroll = 0;
    }
    k if common_key_events::down_event(k, &app.user_config.keys) => {
      let max = app.activity_log().len().saturating_sub(1);
      app.view.activity_log_scroll = (app.view.activity_log_scroll + 1).min(max);
    }
    k if common_key_events::up_event(k, &app.user_config.keys) => {
      app.view.activity_log_scroll = app.view.activity_log_scroll.saturating_sub(1);
    }
    Key::Char('c') => {
      app.clear_activity_log();
      app.view.activity_log_scroll = 0;
    }
    _ => {}
  }
}
