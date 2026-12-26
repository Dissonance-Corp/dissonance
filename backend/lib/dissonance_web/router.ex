defmodule DissonanceWeb.Router do
  use DissonanceWeb, :router

  # ---------------------------------------------------------------------------
  # Pipelines
  # ---------------------------------------------------------------------------

  pipeline :api do
    plug :accepts, ["json"]
    plug :fetch_session
    plug DissonanceWeb.AuthPlug
  end

  pipeline :auth do
    plug :accepts, ["html", "json"]
    plug :fetch_session
  end

  pipeline :auth_rate_limit do
    plug DissonanceWeb.AuthRateLimit
  end

  pipeline :require_auth do
    plug DissonanceWeb.RequireAuthPlug
    # A guest from another instance: what belongs to their home is refused here.
    plug DissonanceWeb.GuestGuard
  end

  # The platform owner or an admin (Dissonance.Accounts.PlatformRole).
  pipeline :require_admin do
    plug DissonanceWeb.RequireAuthPlug
    plug DissonanceWeb.RequireAdminPlug, :admin
  end

  # The whole Dissonance team: owner, admins and staff (support).
  pipeline :require_team do
    plug DissonanceWeb.RequireAuthPlug
    plug DissonanceWeb.RequireAdminPlug, :team
  end

  # The release workflow (X-Release-Token) or an admin.
  pipeline :release_publisher do
    plug DissonanceWeb.ReleaseTokenPlug
  end

  # The Cast Receiver (a page on a TV): its own bearer token, never the cookie.
  pipeline :cast_receiver do
    plug DissonanceWeb.AuthRateLimit
  end

  # ---------------------------------------------------------------------------
  # Health (public, no session needed)
  # ---------------------------------------------------------------------------

  scope "/", DissonanceWeb do
    pipe_through :api

    get "/health", HealthController, :index
    # Same probe under /api: reverse proxies that only forward /api, /auth
    # and /socket to the backend still expose it (desktop start page).
    get "/api/health", HealthController, :index
    # The outside checks of ./dissonance setup (docs/setup-wizard.md, decision 4).
    get "/api/selfhost/ip", SelfhostController, :ip
    post "/api/selfhost/reach", SelfhostController, :reach
  end

  # ---------------------------------------------------------------------------
  # OAuth routes — handled by Ueberauth
  # ---------------------------------------------------------------------------

  # Native sign-in code redemption (JSON; outside the browser OAuth flow)
  scope "/auth", DissonanceWeb do
    pipe_through :api

    post "/desktop/exchange", NativeAuthController, :exchange
    post "/desktop/session", NativeAuthController, :session
  end

  # The e-mail provider's delivery events, and LiveKit's room events (time in voice, for the BI).
  # No session: the signature is the credential.
  scope "/api/webhooks", DissonanceWeb do
    post "/resend", ResendWebhookController, :create
    post "/livekit", LiveKitWebhookController, :create
    # The payment provider's events (docs/hosting-plans.md, section 7).
    post "/abacatepay", BillingWebhookController, :create
  end

  # Username + password accounts (rate limited)
  scope "/auth/password", DissonanceWeb do
    pipe_through [:api, :auth_rate_limit]

    post "/login", PasswordAuthController, :login
    post "/login/verify", PasswordAuthController, :verify
    post "/register", PasswordAuthController, :register
    # Set / reset the password through an e-mailed link (see PasswordRecovery)
    post "/forgot", PasswordAuthController, :forgot
    post "/reset/check", PasswordAuthController, :check_token
    post "/reset", PasswordAuthController, :reset
  end

  scope "/auth", DissonanceWeb do
    pipe_through :auth

    get "/google", AuthController, :request
    get "/google/callback", AuthController, :callback
    get "/desktop/google", AuthController, :native_request
    delete "/logout", AuthController, :logout
  end

  # ---------------------------------------------------------------------------
  # Public API (no auth required)
  # ---------------------------------------------------------------------------

  # (none for now)

  # The Receiver of a call's shared screen cast (`Dissonance.ScreenCast`): the launch token is its credential.
  scope "/api/screen-cast/receiver", DissonanceWeb do
    pipe_through :cast_receiver

    post "/authorize", ScreenCastController, :authorize
  end

  # ---------------------------------------------------------------------------
  # Public invite preview (no auth)
  # ---------------------------------------------------------------------------

  scope "/api", DissonanceWeb do
    pipe_through :api

    get "/invites/:code", ServerController, :preview_invite

    # Custom emoji images by id (`<:name:id>` in messages); public, like
    # Discord's. Under /api so every reverse proxy forwards it.
    get "/emojis/:id", EmojiController, :image
    get "/stickers/:id", StickerController, :image
    get "/stickers/:id/info", StickerController, :info
    # A link preview's image, through the server; only URLs it signed (LinkPreviews).
    get "/link-previews/image", LinkPreviewController, :image

    # Desktop app builds this server hands out (the apps' updaters read these).
    get "/desktop/releases/:client", DesktopReleaseController, :index
    get "/desktop/releases/:client/latest", DesktopReleaseController, :latest
    get "/desktop/feed/:client/:file", DesktopReleaseController, :feed
  end

  # ---------------------------------------------------------------------------
  # Federation: what other instances call (docs/federation.md). 404 while FEDERATION is off.
  # No session: the instance's signature is the credential.
  # ---------------------------------------------------------------------------

  pipeline :federation do
    plug :accepts, ["json"]
    plug DissonanceWeb.FederationPlug, :enabled
  end

  pipeline :federation_signed do
    plug DissonanceWeb.FederationPlug, :signed
  end

  scope "/api/federation", DissonanceWeb do
    pipe_through :federation

    get "/instance", FederationController, :instance
    # A guest's app trades its home's identity token for a session here (no session yet).
    post "/guest-session", FederationGuestController, :guest_session
  end

  # Home side: a signed-in person's app asks for an identity token for another instance.
  scope "/api/federation", DissonanceWeb do
    pipe_through [:api, :require_auth, :federation]

    post "/identity-token", FederationGuestController, :identity_token
    get "/connections", FederationGuestController, :connections
    patch "/connections/:domain", FederationGuestController, :update_connection
  end

  scope "/api/federation/v1", DissonanceWeb do
    pipe_through [:federation, :federation_signed]

    post "/inbox", FederationController, :inbox
    # "Is there a `bruno` here?" (friends across instances, docs/federation.md section 8).
    get "/users/:username", FederationController, :user
    # Status between friends (docs/federation.md section 10).
    post "/presence", FederationController, :presence
    # Notifications for its people visiting there (docs/federation.md section 10).
    post "/notify", FederationController, :notify
    # Reports its team passes on (docs/federation.md section 11).
    post "/reports", FederationController, :reports
    # Direct messages across instances (docs/federation.md section 9).
    post "/dm", FederationDirectController, :open
    post "/dm/:id/events", FederationDirectController, :append
    get "/dm/:id/events", FederationDirectController, :events
    post "/dm/:id/messages/:message_id", FederationDirectController, :message
    post "/dm/:id/group", FederationDirectController, :group
    post "/dm/:id/typing", FederationDirectController, :typing
    # Calls (Dissonance.Federation.DirectCalls).
    post "/dm/:id/call", FederationDirectController, :dm_call
    get "/dm/:id/call", FederationDirectController, :current_call
    post "/dm/:id/call-state", FederationDirectController, :call_state
    # The sealed files of those messages (Dissonance.Federation.DirectFiles).
    post "/dm/:id/files", FederationDirectController, :files
    get "/dm/:id/uploads/:upload_id", FederationDirectController, :upload
    get "/dm/:id/messages/:message_id/files/:index", FederationDirectController, :file
    get "/e2ee/devices", FederationDirectController, :devices
    post "/e2ee/key-packages", FederationDirectController, :key_packages
  end

  scope "/api", DissonanceWeb do
    pipe_through [:api, :release_publisher]

    post "/desktop/releases", DesktopReleaseController, :create
  end

  # ---------------------------------------------------------------------------
  # Protected API (requires valid session)
  # ---------------------------------------------------------------------------

  scope "/api", DissonanceWeb do
    pipe_through [:api, :require_auth]

    get "/me", AccountController, :me
    patch "/me", AccountController, :update
    get "/me/2fa", TwoFactorController, :show
    get "/me/sessions", SessionController, :index
    get "/me/blocks", BlockController, :index
    # The person's server rail (order and folders).
    get "/rail", RailController, :show
    put "/rail", RailController, :update
    post "/users/:id/block", BlockController, :create
    delete "/users/:id/block", BlockController, :delete
    delete "/me/sessions", SessionController, :delete_others
    delete "/me/sessions/:id", SessionController, :delete
    post "/me/2fa/setup", TwoFactorController, :setup
    post "/me/2fa/enable", TwoFactorController, :enable
    post "/me/2fa/disable", TwoFactorController, :disable
    post "/me/2fa/backup-codes", TwoFactorController, :backup_codes
    get "/me/server-activity", ServerActivityController, :index
    # Every custom emoji the user can use (all their servers).
    get "/me/emojis", EmojiController, :usable
    get "/me/stickers", StickerController, :usable

    get "/gifs/status", GifController, :status
    get "/gifs/trending", GifController, :trending
    get "/gifs/search", GifController, :search
    get "/me/gifs/favorites", GifController, :favorites
    post "/me/gifs/favorites", GifController, :add_favorite
    delete "/me/gifs/favorites/:id", GifController, :delete_favorite
    get "/servers/:server_id/gifs", GifController, :server_library

    # The person's app sounds (pack, each event's sound/volume/on-off, their own files).
    get "/me/sounds", AppSoundController, :show
    put "/me/sounds/settings", AppSoundController, :update_settings
    post "/me/sounds", AppSoundController, :create
    patch "/me/sounds/:id", AppSoundController, :update
    delete "/me/sounds/:id", AppSoundController, :delete

    # Token de push do aparelho (app Android)
    post "/me/push-token", PushTokenController, :create
    delete "/me/push-token", PushTokenController, :delete

    # Profiles and opt-in game activity (reported by the desktop app)
    get "/users/:id/profile", ProfileController, :show
    get "/users/:id/wow-armory", ProfileController, :wow_armory
    post "/me/activity", ProfileController, :activity
    delete "/me/games", ProfileController, :clear_games
    # The game's icon (sent by the desktop app) and its Steam cover
    put "/me/game-icon", GameArtController, :put_icon
    get "/users/:user_id/game-icon", GameArtController, :icon
    get "/steam/apps/:app_id/header", GameArtController, :steam_header
    # Whether WoW Forever is up (opt-in, shown in the rail)
    get "/wow/forever-status", WowStatusController, :show

    # Uploads
    post "/upload", UploadController, :create
    # Fresh signed links for message attachments (Dissonance.AttachmentLinks)
    post "/attachments/links", AttachmentLinksController, :create

    # Servers
    get "/servers", ServerController, :index
    post "/servers", ServerController, :create
    post "/servers/join", ServerController, :join
    get "/servers/:server_id", ServerController, :show
    patch "/servers/:server_id", ServerController, :update
    delete "/servers/:server_id", ServerController, :delete
    delete "/servers/:server_id/members/me", ServerController, :leave
    post "/servers/:server_id/transfer", ServerController, :transfer
    get "/servers/:server_id/plan", ServerController, :plan
    # Paying for seats (docs/hosting-plans.md, step 3).
    get "/servers/:server_id/billing", BillingController, :show
    post "/servers/:server_id/billing/checkout", BillingController, :checkout
    post "/servers/:server_id/billing/subscriptions/:id/sync", BillingController, :sync
    delete "/servers/:server_id/billing/subscriptions/:id", BillingController, :cancel
    get "/servers/:server_id/invites", ServerController, :list_invites
    post "/servers/:server_id/invites", ServerController, :create_invite
    delete "/servers/:server_id/invites/:code", ServerController, :delete_invite

    # Roles (membership checked by ServerMemberPlug; rules in Dissonance.Servers)
    get "/servers/:server_id/roles", RoleController, :index
    post "/servers/:server_id/roles", RoleController, :create
    put "/servers/:server_id/roles/order", RoleController, :reorder
    patch "/servers/:server_id/roles/:id", RoleController, :update
    delete "/servers/:server_id/roles/:id", RoleController, :delete
    put "/servers/:server_id/members/:user_id/roles/:role_id", RoleController, :add_member_role

    delete "/servers/:server_id/members/:user_id/roles/:role_id",
           RoleController,
           :remove_member_role

    get "/servers/:server_id/members/:user_id/overview", MemberController, :overview
    get "/servers/:server_id/members/:user_id/messages", MemberController, :messages
    delete "/servers/:server_id/members/:user_id", MemberController, :kick
    post "/servers/:server_id/members/:user_id/ban", MemberController, :ban
    put "/servers/:server_id/members/:user_id/timeout", MemberController, :timeout
    get "/servers/:server_id/automod", AutoModController, :show
    patch "/servers/:server_id/automod", AutoModController, :update
    get "/servers/:server_id/automod/flags", AutoModController, :flags
    post "/servers/:server_id/automod/flags/:id/resolve", AutoModController, :resolve
    get "/servers/:server_id/bans", MemberController, :bans
    delete "/servers/:server_id/bans/:user_id", MemberController, :unban
    put "/servers/:server_id/members/:user_id/voice-mute", MemberController, :voice_mute

    post "/servers/:server_id/members/:user_id/voice-disconnect",
         MemberController,
         :voice_disconnect

    post "/servers/:server_id/members/:user_id/voice-move", MemberController, :voice_move

    # Soundboard
    get "/servers/:server_id/sounds", SoundController, :index
    post "/servers/:server_id/sounds", SoundController, :create
    patch "/servers/:server_id/sounds/:id", SoundController, :update
    delete "/servers/:server_id/sounds/:id", SoundController, :delete
    post "/servers/:server_id/sounds/:id/play", SoundController, :play

    # Custom emoji
    get "/servers/:server_id/emojis", EmojiController, :index
    post "/servers/:server_id/emojis", EmojiController, :create
    patch "/servers/:server_id/emojis/:id", EmojiController, :update
    delete "/servers/:server_id/emojis/:id", EmojiController, :delete
    get "/servers/:server_id/stickers", StickerController, :index
    post "/servers/:server_id/stickers", StickerController, :create
    patch "/servers/:server_id/stickers/:id", StickerController, :update
    delete "/servers/:server_id/stickers/:id", StickerController, :delete

    # Channels (all require server membership via ServerMemberPlug scoped below)
    get "/servers/:server_id/channels", ChannelController, :index
    post "/servers/:server_id/channels", ChannelController, :create
    post "/servers/:server_id/categories", ChannelController, :create_category
    patch "/servers/:server_id/channels/:id", ChannelController, :update
    delete "/servers/:server_id/channels/:id", ChannelController, :delete

    # Messages
    get "/channels/:channel_id/messages", MessagesController, :index
    post "/channels/:channel_id/messages", MessagesController, :create
    # Threads: a thread is a channel; its messages use the routes above.
    post "/channels/:channel_id/messages/:message_id/thread", ThreadController, :create
    get "/channels/:channel_id/threads", ThreadController, :index
    get "/threads/:id", ThreadController, :show
    patch "/threads/:id", ThreadController, :update
    delete "/threads/:id", ThreadController, :delete
    put "/threads/:id/follow", ThreadController, :follow
    delete "/threads/:id/follow", ThreadController, :unfollow

    # Search
    get "/servers/:server_id/search", SearchController, :index

    # Polls
    get "/channels/:channel_id/polls", PollsController, :index
    post "/polls", PollsController, :create
    get "/polls/:id", PollsController, :show
    patch "/polls/:id", PollsController, :update
    delete "/polls/:id", PollsController, :delete
    post "/polls/:id/votes", PollsController, :vote
    post "/polls/:id/options", PollsController, :suggest_option
    post "/polls/:id/comments", PollsController, :comment
    get "/themes/mine", ThemeController, :mine
    get "/themes", ThemeController, :index
    post "/themes", ThemeController, :create
    get "/themes/:id", ThemeController, :show
    patch "/themes/:id", ThemeController, :update
    delete "/themes/:id", ThemeController, :delete
    post "/themes/:id/use", ThemeController, :use_theme
    get "/calendar", CalendarController, :index
    post "/calendar", CalendarController, :create
    get "/calendar/people", CalendarController, :people
    get "/calendar/servers", CalendarController, :servers
    post "/calendar/:id/accept", CalendarController, :accept
    post "/calendar/:id/decline", CalendarController, :decline
    post "/calendar/:id/attend", CalendarController, :attend
    delete "/calendar/:id", CalendarController, :delete

    # Inbox: mentions, replies, reminders, calendar and friends (Dissonance.Inbox)
    get "/inbox", InboxController, :index
    post "/inbox/read", InboxController, :read
    delete "/inbox/:id", InboxController, :delete

    # Message reminders
    get "/reminders", RemindersController, :index
    post "/reminders", RemindersController, :create
    delete "/reminders/:id", RemindersController, :delete

    # Focus mode (silenced channels + summary)
    get "/focus/muted", FocusController, :index
    put "/channels/:channel_id/mute", FocusController, :mute
    delete "/channels/:channel_id/mute", FocusController, :unmute
    put "/channels/:channel_id/notifications", FocusController, :notifications
    get "/channels/:channel_id/focus-summary", FocusController, :summary
    put "/servers/:server_id/mute", FocusController, :mute_server
    delete "/servers/:server_id/mute", FocusController, :unmute_server
    put "/servers/:server_id/notifications", FocusController, :server_notifications

    # Friends
    get "/friends", FriendsController, :index
    get "/friends/requests", FriendsController, :list_requests
    post "/friends/requests", FriendsController, :create_request
    post "/friends/requests/:id/accept", FriendsController, :accept_request
    delete "/friends/requests/:id", FriendsController, :decline_request
    post "/friends/:id/nudge", FriendsController, :nudge
    delete "/friends/:id", FriendsController, :delete

    # Direct Messages
    get "/dm", DmController, :index
    post "/dm", DmController, :create
    get "/dm/:id", DmController, :show
    # Group DMs: rename or change the icon, add people, remove one (or leave).
    patch "/dm/:id", DmController, :update
    post "/dm/:id/members", DmController, :add_members
    delete "/dm/:id/members/:user_id", DmController, :remove_member
    get "/dm/:id/messages", DmController, :list_messages
    post "/dm/:id/messages", DmController, :create_message
    post "/dm/:id/report", DmController, :report

    # End-to-end encrypted messages (docs/e2ee.md): this app's device and key packages,
    # and the devices of a conversation's people.
    get "/e2ee/device", E2eeController, :show_device
    post "/e2ee/device", E2eeController, :register_device
    delete "/e2ee/device", E2eeController, :delete_device
    post "/e2ee/device-signatures", E2eeController, :sign_devices
    get "/e2ee/key-packages", E2eeController, :key_package_status
    post "/e2ee/key-packages", E2eeController, :put_key_packages
    get "/dm/:id/e2ee/devices", E2eeController, :conversation_devices
    post "/dm/:id/e2ee/key-packages", E2eeController, :claim_key_packages
    # An encrypted conversation: turning it on, its sequence, and waiting welcomes.
    get "/dm/:id/e2ee", E2eeConversationController, :show
    post "/dm/:id/e2ee", E2eeConversationController, :enable
    get "/dm/:id/e2ee/events", E2eeConversationController, :events
    post "/dm/:id/e2ee/events", E2eeConversationController, :append
    get "/e2ee/welcomes", E2eeConversationController, :welcomes
    delete "/e2ee/welcomes/:id", E2eeConversationController, :ack_welcome
    # The person's backup of their encrypted conversations (docs/e2ee.md §15).
    get "/e2ee/backup", E2eeBackupController, :show
    put "/e2ee/backup", E2eeBackupController, :put
    delete "/e2ee/backup", E2eeBackupController, :delete
    get "/e2ee/backup/records", E2eeBackupController, :list
    post "/e2ee/backup/records", E2eeBackupController, :write
    # Calls between two friends (Dissonance.DmCalls)
    get "/dm-calls", DmCallController, :index
    post "/dm/:id/call", DmCallController, :start
    post "/dm/:id/call/accept", DmCallController, :accept
    post "/dm/:id/call/decline", DmCallController, :decline
    post "/dm/:id/call/join", DmCallController, :join
    post "/dm/:id/call/leave", DmCallController, :leave

    # Presence
    get "/presence", PresenceController, :index
    get "/users/:id/presence", PresenceController, :show

    # Voice
    post "/channels/:channel_id/voice/token", VoiceController, :token
    post "/channels/:channel_id/voice/leave", VoiceController, :leave

    # Cast of a call's shared screen to a TV
    get "/screen-cast/config", ScreenCastController, :config
    post "/channels/:channel_id/screen-cast/launch", ScreenCastController, :launch

    # Still picture of a live, shown before choosing to watch it
    put "/channels/:channel_id/live/thumbnail", LiveThumbnailController, :update
    delete "/channels/:channel_id/live/thumbnail", LiveThumbnailController, :delete
    get "/channels/:channel_id/live/:user_id/thumbnail", LiveThumbnailController, :show
  end

  # ---------------------------------------------------------------------------
  # Admin API. What each account may do inside follows the platform ladder
  # (Dissonance.Accounts.PlatformRole): nobody acts on their own rung or above.
  # ---------------------------------------------------------------------------

  # The whole team, staff included: look and help, no power inside servers.
  scope "/api/admin", DissonanceWeb do
    pipe_through [:api, :require_team]

    get "/analytics", AnalyticsController, :index
    # The BI read from the daily aggregates, with filters (Dissonance.Analytics.Report).
    get "/analytics/v2", AnalyticsController, :report
    get "/analytics/servers", AnalyticsController, :servers

    get "/users", AdminController, :list_users
    delete "/users/:id/access", AdminController, :revoke_access
    post "/users/:id/suspend", AdminController, :suspend
    delete "/users/:id/suspend", AdminController, :unsuspend

    get "/reports", AdminController, :list_reports
    get "/reports/:id", AdminController, :show_report
    post "/reports/:id/resolve", AdminController, :resolve_report
    # To the team of the reported person's instance (docs/federation.md section 11).
    post "/reports/:id/pass-on", AdminController, :pass_on_report

    get "/servers", AdminController, :list_servers
  end

  # The platform owner and admins.
  scope "/api/admin", DissonanceWeb do
    pipe_through [:api, :require_admin]

    put "/users/:id/role", AdminController, :set_role
    # Lost phone and backup codes: turn two-factor off (admins only, logged, e-mailed).
    delete "/users/:id/2fa", AdminController, :reset_two_factor
    # Older apps: the same as giving the role "admin".
    post "/users/:id/promote", AdminController, :promote_user

    get "/allowed-emails", AdminController, :list_allowed_emails
    post "/allowed-emails", AdminController, :add_allowed_email
    delete "/allowed-emails/:email", AdminController, :remove_allowed_email

    get "/account-invites", AdminController, :list_account_invites
    post "/account-invites", AdminController, :create_account_invite
    delete "/account-invites/:id", AdminController, :delete_account_invite

    get "/logs", AdminController, :list_logs

    # Possible attacks: what the backend refused, minute by minute, and blocking an address
    # (Dissonance.Security).
    get "/security", AdminSecurityController, :show
    post "/security/blocks", AdminSecurityController, :block
    delete "/security/blocks/:ip", AdminSecurityController, :unblock

    # Any server, entered without being seen (Servers.enter_hidden/2).
    post "/servers/:id/enter", AdminController, :enter_server
    delete "/servers/:id/enter", AdminController, :leave_server

    # Federation: this instance's key and the instances it talks to (docs/federation.md).
    get "/federation", AdminFederationController, :show
    post "/federation/peers", AdminFederationController, :add_peer
    patch "/federation/peers/:domain", AdminFederationController, :update_peer
    post "/federation/peers/:domain/ping", AdminFederationController, :ping_peer
    delete "/federation/peers/:domain", AdminFederationController, :delete_peer
    post "/federation/key/rotate", AdminFederationController, :rotate_key
  end
end
