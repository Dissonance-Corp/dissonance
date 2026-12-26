defmodule Dissonance.MailerFromTest do
  @moduledoc """
  `RESEND_FROM` in every shape people write it. On 2026-11-09 the production value had lost its
  `< >` ("Dissonance noreply@…"), the whole text was used as the address and every e-mail
  failed with `invalid_sender`.
  """
  use ExUnit.Case, async: false

  import Dissonance.Mailer, only: [parse_from: 1]

  test "name and address in brackets, quoted or not" do
    assert parse_from("Dissonance <noreply@dissonance.com.br>") == {"Dissonance", "noreply@dissonance.com.br"}
    assert parse_from(~s("Equipe Dissonance" <noreply@dissonance.com.br>)) == {"Equipe Dissonance", "noreply@dissonance.com.br"}
    assert parse_from("  Dissonance   <noreply@dissonance.com.br>  ") == {"Dissonance", "noreply@dissonance.com.br"}
  end

  test "an address alone, with or without brackets" do
    assert parse_from("noreply@dissonance.com.br") == {"Dissonance", "noreply@dissonance.com.br"}
    assert parse_from("<noreply@dissonance.com.br>") == {"Dissonance", "noreply@dissonance.com.br"}
  end

  test "name and address without the brackets" do
    assert parse_from("Dissonance noreply@dissonance.com.br") == {"Dissonance", "noreply@dissonance.com.br"}
    assert parse_from("Equipe Dissonance noreply@dissonance.com.br") == {"Equipe Dissonance", "noreply@dissonance.com.br"}
  end

  test "from/0 reads RESEND_FROM as written (runtime.exs) or the default pair (config.exs)" do
    previous = Application.get_env(:dissonance, :mail_from)
    on_exit(fn -> Application.put_env(:dissonance, :mail_from, previous) end)

    Application.put_env(:dissonance, :mail_from, "Dissonance noreply@dissonance.com.br")
    assert Dissonance.Mailer.from() == {"Dissonance", "noreply@dissonance.com.br"}

    Application.put_env(:dissonance, :mail_from, {"Dissonance", "noreply@example.com"})
    assert Dissonance.Mailer.from() == {"Dissonance", "noreply@example.com"}
  end
end
