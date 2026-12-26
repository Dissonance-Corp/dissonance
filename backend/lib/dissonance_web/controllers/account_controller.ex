defmodule DissonanceWeb.AccountController do
  @moduledoc """
  API endpoints for the current user's account.
  """

  use DissonanceWeb, :controller
  alias Dissonance.Accounts
  alias Dissonance.PresenceStatus

  # No session token here: the web app signs in with the HttpOnly cookie (the socket too),
  # so no script on the page can read it; the native apps already have theirs.
  defp user_json(user) do
    %{
      id: user.id,
      email: user.email,
      username: user.username,
      displayName: user.display_name,
      avatarUrl: user.avatar_url,
      status: user.status,
      role: user.role,
      allowNudges: user.allow_nudges,
      bio: user.bio,
      bannerColor: user.banner_color,
      showGameActivity: user.show_game_activity,
      showWowStatus: user.show_wow_status,
      # Friend requests from other instances (docs/federation.md section 8).
      federatedRequests: user.federated_requests,
      # Status shown to friends on other instances (docs/federation.md section 10).
      federatedPresence: user.federated_presence,
      # Whether this instance talks to others: the apps show the federation settings only then.
      federation: Dissonance.Federation.enabled?(),
      twoFactorEnabled: Dissonance.Accounts.TwoFactor.enabled?(user)
    }
  end

  # GET /api/me — returns the current authenticated user
  def me(conn, _params) do
    json(conn, %{data: user_json(conn.assigns.current_user)})
  end

  # PATCH /api/me — updates the current authenticated user's profile
  def update(conn, params) do
    user = conn.assigns.current_user

    attrs = %{}

    attrs =
      if Map.has_key?(params, "displayName"),
        do: Map.put(attrs, :display_name, params["displayName"]),
        else: attrs

    attrs =
      if Map.has_key?(params, "display_name"),
        do: Map.put(attrs, :display_name, params["display_name"]),
        else: attrs

    attrs =
      if Map.has_key?(params, "avatarUrl"),
        do: Map.put(attrs, :avatar_url, params["avatarUrl"]),
        else: attrs

    attrs =
      if Map.has_key?(params, "avatar_url"),
        do: Map.put(attrs, :avatar_url, params["avatar_url"]),
        else: attrs

    # The manual status preference. Connected sessions follow through PubSub (see
    # `Accounts.update_user/2`); "offline" is accepted as an alias of "invisible".
    attrs =
      case Map.fetch(params, "status") do
        {:ok, status} -> Map.put(attrs, :status, PresenceStatus.normalize(status) || status)
        :error -> attrs
      end

    attrs =
      if is_boolean(params["allowNudges"]),
        do: Map.put(attrs, :allow_nudges, params["allowNudges"]),
        else: attrs

    attrs =
      if is_boolean(params["federatedRequests"]),
        do: Map.put(attrs, :federated_requests, params["federatedRequests"]),
        else: attrs

    attrs =
      if is_boolean(params["federatedPresence"]),
        do: Map.put(attrs, :federated_presence, params["federatedPresence"]),
        else: attrs

    attrs =
      if is_boolean(params["showGameActivity"]),
        do: Map.put(attrs, :show_game_activity, params["showGameActivity"]),
        else: attrs

    attrs =
      if is_boolean(params["showWowStatus"]),
        do: Map.put(attrs, :show_wow_status, params["showWowStatus"]),
        else: attrs

    attrs =
      if is_binary(params["bio"]),
        do: Map.put(attrs, :bio, String.trim(params["bio"])),
        else: attrs

    attrs =
      if is_binary(params["bannerColor"]),
        do: Map.put(attrs, :banner_color, params["bannerColor"]),
        else: attrs

    case Accounts.update_user(user, attrs) do
      {:ok, updated} ->
        # Friends on other instances hear at once when they stop (or start) showing it.
        if Map.has_key?(attrs, :federated_presence),
          do: Dissonance.Federation.Presence.changed(updated.id)

        json(conn, %{data: user_json(updated)})

      {:error, _changeset} ->
        conn |> put_status(422) |> json(%{error: "Validation failed"})
    end
  end
end
