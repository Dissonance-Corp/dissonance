//! The platform ladder, the same as the backend's `Dissonance.Accounts.PlatformRole` and
//! the web's `lib/platformRoles.ts`: owner > admin > staff > member. An account acts only on
//! accounts below it and only gives roles below its own. Owners are all equal, and nobody
//! becomes one through the app.

/// Every role, top to bottom.
pub const ROLES: [&str; 4] = ["owner", "admin", "staff", "member"];

/// 0 for an owner … 3 for a member (anything unknown counts as a member).
pub fn rank(role: &str) -> usize {
    ROLES.iter().position(|r| *r == role).unwrap_or(3)
}

/// Owner, admin or staff: may open the admin panel.
pub fn is_team(role: &str) -> bool {
    rank(role) <= 2
}

/// Owner or admin: power in every server, hidden entry, team log, sign-ups.
pub fn is_platform_admin(role: &str) -> bool {
    rank(role) <= 1
}

/// Whether `actor` may act on `target` (disconnect them): on the team, strictly above,
/// not themselves. Each is `(id, role)`.
pub fn can_act_on(actor: (&str, &str), target: (&str, &str)) -> bool {
    actor.0 != target.0 && is_team(actor.1) && rank(actor.1) < rank(target.1)
}

/// The roles `actor` may give `target`, top to bottom, without the one they already have.
pub fn assignable(actor: (&str, &str), target: (&str, &str)) -> Vec<&'static str> {
    if actor.0 == target.0 || !is_platform_admin(actor.1) || rank(actor.1) >= rank(target.1) {
        return Vec::new();
    }
    ROLES.iter().copied().filter(|r| *r != target.1 && rank(r) > rank(actor.1)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: (&str, &str) = ("o", "owner");
    const ADMIN: (&str, &str) = ("a", "admin");
    const STAFF: (&str, &str) = ("s", "staff");
    const MEMBER: (&str, &str) = ("m", "member");

    #[test]
    fn ranks_the_roles() {
        assert_eq!(["owner", "admin", "staff", "member", "king"].map(rank), [0, 1, 2, 3, 3]);
        assert!(is_team("staff") && !is_team("member"));
        assert!(is_platform_admin("owner") && !is_platform_admin("staff"));
    }

    #[test]
    fn owners_give_admin_but_never_owner_and_leave_each_other_alone() {
        assert_eq!(assignable(OWNER, MEMBER), ["admin", "staff"]);
        assert_eq!(assignable(OWNER, ADMIN), ["staff", "member"]);
        assert!(assignable(OWNER, ("o2", "owner")).is_empty());
        assert!(assignable(OWNER, OWNER).is_empty());
        assert!(!can_act_on(OWNER, ("o2", "owner")));
    }

    #[test]
    fn admins_give_staff_and_never_touch_admins() {
        assert_eq!(assignable(ADMIN, MEMBER), ["staff"]);
        assert_eq!(assignable(ADMIN, STAFF), ["member"]);
        assert!(assignable(ADMIN, ("a2", "admin")).is_empty());
        assert!(!can_act_on(ADMIN, ("a2", "admin")));
    }

    #[test]
    fn staff_disconnect_members_only() {
        assert!(assignable(STAFF, MEMBER).is_empty());
        assert!(can_act_on(STAFF, MEMBER));
        assert!(!can_act_on(STAFF, ("s2", "staff")));
        assert!(!can_act_on(MEMBER, ("m2", "member")));
    }
}
