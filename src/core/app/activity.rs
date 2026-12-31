use super::*;
use std::collections::VecDeque;

const MAX_ACTIVITY_ENTRIES: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityCategory {
  Download,
  Fetch,
  Save,
  Sync,
  Playback,
  Error,
}

impl ActivityCategory {
  pub fn label(self) -> &'static str {
    match self {
      Self::Download => "DL",
      Self::Fetch => "FETCH",
      Self::Save => "SAVE",
      Self::Sync => "SYNC",
      Self::Playback => "PLAY",
      Self::Error => "ERR",
    }
  }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityStatus {
  InProgress,
  Done,
  Failed,
  Info,
}

impl ActivityStatus {
  pub fn symbol(self) -> &'static str {
    match self {
      Self::InProgress => "●",
      Self::Done => "✓",
      Self::Failed => "✕",
      Self::Info => "·",
    }
  }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityLogEntry {
  pub id: u64,
  pub timestamp: String,
  pub category: ActivityCategory,
  pub status: ActivityStatus,
  pub message: String,
}

pub(crate) fn classify_activity_message(msg: &str, is_error: bool) -> (ActivityCategory, ActivityStatus) {
  if is_error {
    return (ActivityCategory::Error, ActivityStatus::Failed);
  }
  let lower = msg.to_lowercase();
  if lower.contains("download") || lower.contains("archiving") || lower.contains("saving") {
    let status = if lower.contains("saved") || lower.contains("archived") || lower.contains("complete") || lower.contains("done") {
      ActivityStatus::Done
    } else if lower.contains("fail") || lower.contains("error") {
      ActivityStatus::Failed
    } else {
      ActivityStatus::InProgress
    };
    let cat = if lower.contains("sav") {
      ActivityCategory::Save
    } else {
      ActivityCategory::Download
    };
    (cat, status)
  } else if lower.contains("saved") || lower.contains("archived") || lower.contains("favorite") {
    (ActivityCategory::Save, ActivityStatus::Done)
  } else if lower.contains("sync") || lower.contains("import") {
    let status = if lower.contains("complete") || lower.contains("done") || lower.contains("restored") {
      ActivityStatus::Done
    } else if lower.contains("fail") || lower.contains("error") {
      ActivityStatus::Failed
    } else {
      ActivityStatus::InProgress
    };
    (ActivityCategory::Sync, status)
  } else if lower.contains("fetch") || lower.contains("loading") || lower.contains("searching") || lower.contains("lyrics") {
    let status = if lower.contains("loaded") || lower.contains("upgraded") || lower.contains("cached") {
      ActivityStatus::Done
    } else if lower.contains("no lyrics") || lower.contains("fail") {
      ActivityStatus::Info
    } else {
      ActivityStatus::InProgress
    };
    (ActivityCategory::Fetch, status)
  } else if msg.starts_with('\u{266a}') || msg.starts_with('♪') || lower.contains("playing") {
    (ActivityCategory::Playback, ActivityStatus::Info)
  } else {
    (ActivityCategory::Fetch, ActivityStatus::Info)
  }
}

impl App {
  pub fn activity_log(&self) -> &VecDeque<ActivityLogEntry> {
    &self.activity_log
  }

  pub fn push_activity(
    &mut self,
    category: ActivityCategory,
    status: ActivityStatus,
    message: impl Into<String>,
  ) -> u64 {
    let msg = message.into().trim_start_matches(['♪', '\u{266a}', ' ']).to_string();
    if msg.is_empty() {
      return 0;
    }
    // Deduplicate identical consecutive entry
    if let Some(front) = self.activity_log.front() {
      if front.message == msg && front.category == category && front.status == status {
        return front.id;
      }
    }
    self.next_activity_id = self.next_activity_id.wrapping_add(1).max(1);
    let id = self.next_activity_id;
    let timestamp = chrono::Local::now().format("%H:%M:%S").to_string();
    self.activity_log.push_front(ActivityLogEntry {
      id,
      timestamp,
      category,
      status,
      message: msg,
    });
    while self.activity_log.len() > MAX_ACTIVITY_ENTRIES {
      self.activity_log.pop_back();
    }
    id
  }

  #[allow(dead_code)]
  pub fn update_activity(&mut self, id: u64, status: ActivityStatus, message: impl Into<String>) {
    if let Some(entry) = self.activity_log.iter_mut().find(|e| e.id == id) {
      entry.status = status;
      entry.message = message.into();
    }
  }

  pub fn clear_activity_log(&mut self) {
    self.activity_log.clear();
  }
}
