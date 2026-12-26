defmodule Dissonance.Accounts.User do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "users" do
    field :email, :string
    # When we learned the address belongs to the person (see PasswordRecovery).
    field :email_verified_at, :utc_datetime
    field :google_sub, :string
    field :username, :string
    field :password_hash, :string, redact: true
    field :password, :string, virtual: true, redact: true
    field :display_name, :string
    field :avatar_url, :string
    # The status the user chose by hand (see Dissonance.PresenceStatus). Never "offline":
    # being offline is having no connection, not a preference.
    field :status, :string, default: "online"
    field :role, :string, default: "member"
    # Set while the account is suspended (Accounts.suspend/2): no sign-in, no session.
    field :suspended_at, :utc_datetime
    field :allow_nudges, :boolean, default: true
    field :bio, :string
    field :banner_color, :string
    field :show_game_activity, :boolean, default: true
    # Opt-in: the rail shows whether WoW Forever is up (Dissonance.WowForeverStatus).
    field :show_wow_status, :boolean, default: false
    # Two-factor sign-in (Dissonance.Accounts.TwoFactor); the secrets are encrypted.
    field :totp_secret, :binary, redact: true
    field :totp_pending_secret, :binary, redact: true
    field :totp_enabled_at, :utc_datetime
    field :totp_last_step, :integer
    # A guest from another instance (docs/federation.md section 7): who they are at home.
    # Both nil for this instance's own accounts.
    field :home_domain, :string
    field :home_user_id, :string
    field :home_avatar_source, :string
    # Someone of another instance: their account key (docs/e2ee.md §15), as their home lists
    # it, for the safety numbers of a conversation with them (docs/federation.md 9.3).
    field :home_account_key, :binary
    # When their device list was last read from their home.
    field :home_devices_at, :utc_datetime
    # That list as their home signed it (`Dissonance.Federation.DeviceLists`).
    field :home_devices_signed, :map
    # Friend requests from other instances (docs/federation.md section 8): off, nobody there
    # can find or ask this person.
    field :federated_requests, :boolean, default: true
    # Status shown to friends on other instances (docs/federation.md section 10).
    field :federated_presence, :boolean, default: true

    has_many :sessions, Dissonance.Accounts.Session
    has_many :server_members, Dissonance.Servers.ServerMember
    has_many :servers, through: [:server_members, :server]

    timestamps()
  end

  @required ~w(email google_sub display_name)a
  @optional ~w(avatar_url status role)a

  def changeset(user, attrs) do
    user
    |> cast(attrs, @required ++ @optional)
    |> Dissonance.Names.tame_change(:display_name)
    |> validate_required(@required)
    |> validate_inclusion(:status, ~w(online away dnd invisible))
    |> validate_inclusion(:role, Dissonance.Accounts.PlatformRole.all())
    |> validate_format(:email, ~r/@/)
    |> unique_constraint(:email)
    |> unique_constraint(:google_sub)
  end

  @doc """
  Only the platform role (`Dissonance.Accounts.PlatformRole`). Works for every account,
  password ones included (they have no Google id for `changeset/2`).
  """
  def role_changeset(user, role) do
    user
    |> change(role: role)
    |> validate_inclusion(:role, Dissonance.Accounts.PlatformRole.all())
  end

  @doc """
  New password account. `username`: 3–32 of a-z 0-9 _ . (stored lowercased);
  `password`: 10–128 chars; `email`: optional, lowercased. Hashes with Argon2id.
  The address of a brand-new account is NOT marked verified: only a mail round-trip
  or Google does that.
  """
  def registration_changeset(user, attrs) do
    user
    |> cast(attrs, [:username, :password, :display_name, :email])
    |> update_change(:username, &(&1 |> String.trim() |> String.downcase()))
    |> update_change(:email, &(&1 |> String.trim() |> String.downcase()))
    |> Dissonance.Names.tame_change(:display_name)
    |> validate_required([:username, :password])
    |> validate_format(:username, ~r/\A[a-z0-9_.]{3,32}\z/,
      message: "use 3–32 letters, digits, _ or ."
    )
    |> validate_length(:password, min: 10, max: 128)
    |> validate_confirmation(:password)
    |> validate_length(:display_name, min: 1, max: 100)
    |> validate_format(:email, ~r/\A[^\s@]+@[^\s@]+\.[^\s@]+\z/)
    |> unique_constraint(:username)
    |> unique_constraint(:email)
    |> put_display_name()
    |> put_password_hash()
  end

  @doc """
  Sets (or replaces) the password of an existing account, hashing with Argon2id.
  Used by the e-mailed link; touches nothing else.
  """
  def password_changeset(user, attrs) do
    user
    |> cast(attrs, [:password])
    |> validate_required([:password])
    |> validate_length(:password, min: 10, max: 128)
    |> validate_confirmation(:password, required: true)
    |> put_password_hash()
  end

  defp put_display_name(cs) do
    case get_field(cs, :display_name) do
      nil -> put_change(cs, :display_name, get_field(cs, :username))
      _ -> cs
    end
  end

  defp put_password_hash(%Ecto.Changeset{valid?: true, changes: %{password: pw}} = cs) do
    cs |> put_change(:password_hash, Argon2.hash_pwd_salt(pw)) |> delete_change(:password)
  end

  defp put_password_hash(cs), do: cs

  @doc """
  A picture this server stored, or the Google one the account came with. Any other address
  would load from a stranger's server for everyone who sees the avatar.
  """
  def allowed_avatar?(url) when is_binary(url),
    do: Regex.match?(~r{\A(/uploads/[A-Za-z0-9._-]+|https://[a-z0-9-]+\.googleusercontent\.com/\S+)\z}, url)

  def allowed_avatar?(_), do: false

  @doc "Whether the account is a guest whose home is another instance."
  def guest?(%__MODULE__{home_domain: domain}), do: is_binary(domain)
  def guest?(_), do: false

  def update_changeset(user, attrs) do
    user
    |> cast(attrs, [
      :display_name,
      :avatar_url,
      :status,
      :allow_nudges,
      :bio,
      :banner_color,
      :show_game_activity,
      :show_wow_status,
      :federated_requests,
      :federated_presence
    ])
    |> Dissonance.Names.tame_change(:display_name)
    # An empty name is cast to nil: without this it skipped the length check and hit the
    # database's NOT NULL (a 500 instead of a 422).
    |> validate_required([:display_name])
    |> validate_length(:display_name, min: 1, max: 100)
    |> validate_length(:bio, max: 300)
    |> validate_format(:banner_color, ~r/\A#[0-9a-fA-F]{6}\z/)
    |> validate_change(:avatar_url, fn :avatar_url, url ->
      if allowed_avatar?(url), do: [], else: [avatar_url: "must be an uploaded picture or the Google one"]
    end)
    |> validate_inclusion(:status, ~w(online away dnd invisible))
  end
end
