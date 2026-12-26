defmodule DissonanceWeb.HealthController do
  use DissonanceWeb, :controller

  @doc """
  Health check endpoint used by Docker Compose and load balancers.
  Returns 200 OK with application status.
  """
  def index(conn, _params) do
    json(conn, %{
      status: "ok",
      app: "dissonance",
      version: Application.spec(:dissonance, :vsn) |> to_string(),
      name: blank_to_nil(System.get_env("SERVER_NAME")),
      # How people get in — clients show only what's offered.
      auth: %{
        google: google_login_enabled?(),
        password: true,
        registration: Dissonance.Accounts.registration_mode(),
        # A chat server's invite also creates an account.
        serverInvites: Dissonance.Accounts.server_invite_signup?(),
        # No accounts yet: the first one created becomes the admin.
        bootstrap: Dissonance.Accounts.bootstrap?()
      },
      # End-to-end encrypted direct messages: the protocols this server can carry
      # (docs/e2ee.md). An app offers encryption only if it knows one of them.
      e2ee: [Dissonance.E2ee.Conversations.protocol()],
      # Hosting is charged here: servers have plans and limits (docs/hosting-plans.md).
      billing: Dissonance.Plans.billing?(),
      # A new server can start with this many days of the paid plan; null: no trial here.
      trialDays: Dissonance.Plans.trial_days()
    })
  end

  # The "Sign in with Google" button is offered only when Google is configured
  # AND switched on (GOOGLE_LOGIN_ENABLED=true). It is off by default: the
  # /auth/google routes stay in place, only the clients stop offering them.
  defp google_login_enabled? do
    System.get_env("GOOGLE_CLIENT_ID", "") != "" and
      String.downcase(System.get_env("GOOGLE_LOGIN_ENABLED", "false")) in ["true", "1", "yes"]
  end

  defp blank_to_nil(nil), do: nil

  defp blank_to_nil(s) do
    case String.trim(s) do
      "" -> nil
      trimmed -> trimmed
    end
  end
end
