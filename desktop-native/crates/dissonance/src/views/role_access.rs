//! Who may do what to whom in a server (the web's `lib/roleAccess.ts`):
//! the same rules as the backend, so the UI can grey an action out with
//! the reason instead of letting the request fail.

use crate::app::DissonanceApp;
use crate::i18n::t;
use dissonance_core::models::{permissions as perm, Role, ServerDetail};

/// Whether I have the owner's powers: the owner, or a platform admin (who
/// has every permission in every server).
pub fn i_own(app: &DissonanceApp, detail: &ServerDetail) -> bool {
    detail.viewer_is_platform_admin || i_am_the_owner(app, detail)
}

/// Whether I am the server's owner (only they can't leave it).
pub fn i_am_the_owner(app: &DissonanceApp, detail: &ServerDetail) -> bool {
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    detail.owner_id.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(&me))
}

/// My highest role's position (lower is higher); a platform admin's is above
/// the owner (-2), the owner's above all roles (-1), `None` without roles
/// (web `myTopPosition`).
fn my_top_position(app: &DissonanceApp, detail: &ServerDetail) -> Option<i64> {
    if detail.viewer_is_platform_admin {
        return Some(-2);
    }
    if i_own(app, detail) {
        return Some(-1);
    }
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    detail
        .members
        .iter()
        .find(|m| m.user_id == me)
        .and_then(|m| detail.roles.iter().filter(|r| !r.is_default && m.role_ids.contains(&r.id)).map(|r| r.position).min())
}

/// Same rule as the backend: @everyone needs "manage roles"; other roles
/// must sit below my highest (the owner's is above all).
pub fn can_edit_role(app: &DissonanceApp, detail: &ServerDetail, role: &Role, perms: i64, owner: bool) -> bool {
    if owner {
        return true;
    }
    if !perm::has(perms, perm::MANAGE_ROLES) {
        return false;
    }
    if role.is_default {
        return true;
    }
    my_top_position(app, detail).is_some_and(|t| t < role.position)
}


/// My highest role must sit strictly above theirs.
fn rank_block(app: &DissonanceApp, detail: &ServerDetail, user_id: &str) -> Option<&'static str> {
    let theirs = detail
        .members
        .iter()
        .find(|m| m.user_id == user_id)
        .and_then(|m| detail.roles.iter().filter(|r| !r.is_default && m.role_ids.contains(&r.id)).map(|r| r.position).min())
        .unwrap_or(i64::MAX);
    match my_top_position(app, detail) {
        Some(mine) if mine < theirs => None,
        _ => Some(t("access.rank")),
    }
}

fn is_me(app: &DissonanceApp, user_id: &str) -> bool {
    app.store.me().is_some_and(|m| m.id.eq_ignore_ascii_case(user_id))
}

/// The owner, out of reach for everyone but a platform admin.
fn is_owner(detail: &ServerDetail, user_id: &str) -> bool {
    !detail.viewer_is_platform_admin && detail.owner_id.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(user_id))
}

/// Why I can't give `role` to (or take it from) `user_id`: None when I can.
/// The backend's three checks (`require_assignable`, web `roleAssignBlockReason`):
/// the role sits below my highest; it carries no permission I lack; and the
/// member is me or ranks below me (nobody changes the owner's roles).
pub fn role_assign_block(app: &DissonanceApp, detail: &ServerDetail, role: &Role, user_id: &str) -> Option<&'static str> {
    let owner = i_own(app, detail);
    let perms = app.store.my_permissions(&detail.id);
    if role.is_default || !can_edit_role(app, detail, role, perms, owner) {
        return Some(t("serverSettings.roles.aboveYoursLong"));
    }
    if !owner && role.permissions & !perms != 0 {
        return Some(t("access.roleHasMore"));
    }
    if is_me(app, user_id) {
        return None;
    }
    if is_owner(detail, user_id) {
        return Some(t("access.ownerRoles"));
    }
    rank_block(app, detail, user_id)
}

/// Whether the server would accept at least one role change for `user_id`
/// (the "Roles" entries show only then).
pub fn can_change_roles_of(app: &DissonanceApp, detail: &ServerDetail, user_id: &str) -> bool {
    detail.roles.iter().any(|r| role_assign_block(app, detail, r, user_id).is_none())
}

/// Why I can't kick or ban `user_id` (None when I can).
pub fn removal_block(app: &DissonanceApp, detail: &ServerDetail, user_id: &str) -> Option<&'static str> {
    if is_me(app, user_id) {
        return Some(t("access.self"));
    }
    if is_owner(detail, user_id) {
        return Some(t("access.ownerRemove"));
    }
    if !i_own(app, detail) && !perm::has(app.store.my_permissions(&detail.id), perm::MANAGE_MEMBERS) {
        return Some(t("access.needManageMembers"));
    }
    rank_block(app, detail, user_id)
}

/// Why I can't silence (`MUTE_MEMBERS`) or disconnect (`MOVE_MEMBERS`)
/// `user_id` in the server's calls (None when I can).
pub fn voice_block(app: &DissonanceApp, detail: &ServerDetail, user_id: &str, permission: i64) -> Option<&'static str> {
    if is_me(app, user_id) {
        return Some(t("access.self"));
    }
    if is_owner(detail, user_id) {
        return Some(t("access.ownerModerate"));
    }
    if !i_own(app, detail) && !perm::has(app.store.my_permissions(&detail.id), permission) {
        return Some(if permission == perm::MUTE_MEMBERS { t("access.needMute") } else { t("access.needMove") });
    }
    rank_block(app, detail, user_id)
}
