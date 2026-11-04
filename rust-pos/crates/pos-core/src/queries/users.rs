//! Consultas de usuarios y credenciales.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserRow {
    pub id: String,
    pub name: String,
    pub username: String,
    pub role: String,
    pub pin_hash: String,
    pub active: bool,
    pub created_at: i64,
}

pub fn get_user_by_id(conn: &Connection, id: &str) -> Result<Option<UserRow>> {
    let row = conn
        .query_row(
            "SELECT id, name, username, role, pin_hash, active, created_at
             FROM users WHERE id = ?1",
            params![id],
            |r| {
                Ok(UserRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    username: r.get(2)?,
                    role: r.get(3)?,
                    pin_hash: r.get(4)?,
                    active: r.get::<_, i64>(5)? != 0,
                    created_at: r.get(6)?,
                })
            },
        )
        .optional()?;
    Ok(row)
}

pub fn get_user_by_username(conn: &Connection, username: &str) -> Result<Option<UserRow>> {
    let row = conn
        .query_row(
            "SELECT id, name, username, role, pin_hash, active, created_at
             FROM users WHERE username = ?1",
            params![username],
            |r| {
                Ok(UserRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    username: r.get(2)?,
                    role: r.get(3)?,
                    pin_hash: r.get(4)?,
                    active: r.get::<_, i64>(5)? != 0,
                    created_at: r.get(6)?,
                })
            },
        )
        .optional()?;
    Ok(row)
}

pub fn list_users(conn: &Connection) -> Result<Vec<UserRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, username, role, pin_hash, active, created_at
         FROM users ORDER BY name ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(UserRow {
            id: r.get(0)?,
            name: r.get(1)?,
            username: r.get(2)?,
            role: r.get(3)?,
            pin_hash: r.get(4)?,
            active: r.get::<_, i64>(5)? != 0,
            created_at: r.get(6)?,
        })
    })?;

    let mut users = Vec::new();
    for u in rows {
        users.push(u?);
    }
    Ok(users)
}

pub fn needs_initial_setup(conn: &Connection) -> Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM users
         WHERE role IN ('owner', 'admin', 'dueño', 'administrador')
           AND active = 1",
        [],
        |r| r.get(0),
    )?;
    Ok(count == 0)
}

pub fn active_admin_count(conn: &Connection) -> Result<i64> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM users
         WHERE role IN ('owner', 'admin', 'dueño', 'administrador')
           AND active = 1",
        [],
        |r| r.get(0),
    )?;
    Ok(count)
}
