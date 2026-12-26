defmodule Dissonance.Mailer.NoDelivery do
  @moduledoc """
  The adapter used while no mail transport is configured: reports failure and logs
  that a message was dropped (never its content, which holds a one-time link, nor
  who it was for).
  """
  use Swoosh.Adapter

  require Logger

  @impl true
  def deliver(%Swoosh.Email{}, _config) do
    Logger.warning(
      "[Mailer] no mail transport configured (set RESEND_API_KEY, or SMTP_HOST): message not sent"
    )

    {:error, :not_configured}
  end
end

defmodule Dissonance.Mailer do
  @moduledoc """
  The transport behind `Dissonance.Mail`; use that module, not this one. The adapter
  comes from the environment (see `config/runtime.exs`):

    * `RESEND_API_KEY` -- Resend (production);
    * `SMTP_HOST` -- any SMTP server (local development with Mailpit);
    * neither -- `Dissonance.Mailer.NoDelivery`: nothing leaves the server.
  """
  use Swoosh.Mailer, otp_app: :dissonance

  @doc "True when a real transport is configured (clients offer e-mail recovery only then)."
  def configured? do
    :dissonance
    |> Application.get_env(__MODULE__, [])
    |> Keyword.get(:adapter, Dissonance.Mailer.NoDelivery)
    |> Kernel.!=(Dissonance.Mailer.NoDelivery)
  end

  @default_name "Dissonance"

  @doc "`{name, address}` every message is sent from (`RESEND_FROM`)."
  def from do
    case Application.get_env(:dissonance, :mail_from, {@default_name, "noreply@dissonance.com.br"}) do
      {_name, _address} = pair -> pair
      text when is_binary(text) -> parse_from(text)
    end
  end

  @doc """
  `RESEND_FROM` as `{name, address}`. Accepts `Name <addr@x>`, `"Name" <addr@x>`, `<addr@x>`,
  a bare `addr@x`, and `Name addr@x` without the brackets (on 2026-11-09 the value had lost
  them and every e-mail failed with `invalid_sender`). Without a name: "Dissonance".
  """
  def parse_from(text) when is_binary(text) do
    text = String.trim(text)

    case Regex.run(~r/\A"?([^<"]*?)"?\s*<([^<>\s]+)>\z/, text) do
      [_, name, address] ->
        {name_or_default(name), address}

      nil ->
        # No brackets: the address is the last word with an @, the name whatever comes before.
        words = String.split(text)

        case Enum.split_with(words, &String.contains?(&1, "@")) do
          {[_ | _] = addresses, name_words} ->
            {name_or_default(Enum.join(name_words, " ")), List.last(addresses)}

          {[], _} ->
            {@default_name, text}
        end
    end
  end

  defp name_or_default(name) do
    case name |> String.trim() |> String.trim("\"") do
      "" -> @default_name
      name -> name
    end
  end
end
