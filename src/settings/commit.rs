use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::config::{self, StoredConfig};
use crate::AppState;

pub fn commit(
    state: &AppState,
    guard: &mut StoredConfig,
    candidate: StoredConfig,
) -> Result<(), String> {
    config::validate(&candidate)?;
    config::save(&state.data_dir, &candidate)
        .map_err(|e| format!("cannot write the config store: {e}"))?;
    *state.cfg.write().unwrap() = Arc::new(candidate.runtime());
    {
        let mut pool = state.pool.write().unwrap();
        *pool = Arc::new(pool.rebuild(candidate.pool_specs()));
    }
    if candidate.history.days != guard.history.days {
        state
            .history
            .clone()
            .reconfigure_retention(candidate.history.days, crate::unix_now());
    }
    *guard = candidate;
    state.config_revision.fetch_add(1, Ordering::SeqCst);
    Ok(())
}
