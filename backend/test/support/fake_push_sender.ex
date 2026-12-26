defmodule Dissonance.Push.FakeSender do
  @moduledoc "Sender dos testes: entrega as mensagens ao processo que chamou, sem rede."

  @behaviour Dissonance.Push.Sender

  @impl true
  def deliver(messages) do
    send(self(), {:push, messages})
    :ok
  end
end
