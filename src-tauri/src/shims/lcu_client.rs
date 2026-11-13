//! Re-export of the LCU client, moved to `companion-backend`. The augment
//! overlay still reads the session and the game version through it.
pub(crate) use companion_backend::lcu_client::lcu_get;
