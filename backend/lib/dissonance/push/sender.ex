defmodule Dissonance.Push.Sender do
  @moduledoc """
  Quem entrega os pushes. Em produção é `Dissonance.Push.Fcm`; os testes usam um
  sender falso (`config :dissonance, :push_sender`).

  Cada mensagem é um mapa `%{token, title, body, url, tag}`.
  """

  @type message :: %{
          token: String.t(),
          title: String.t(),
          body: String.t(),
          url: String.t(),
          tag: String.t()
        }

  @callback deliver([message]) :: :ok
end
