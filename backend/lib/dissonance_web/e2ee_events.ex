defmodule DissonanceWeb.E2eeEvents do
  @moduledoc """
  What an encrypted conversation tells the apps (docs/e2ee.md), next to `DmEvents`:

    * `dm:<id>`: `e2ee_event`, each item of the conversation's sequence as it is accepted
      (a message, an edit, a commit, a proposal), in the shape of `event/1`.
    * `user:<id>`: `e2ee_welcome`, a welcome is waiting for one of this person's devices
      (`GET /api/e2ee/welcomes`).

  A message also goes out the old way (`new_message`, `new_dm`), with a fixed text in
  place of its content and `encrypted: true`: that is what unread marks, toasts and apps
  from before encryption read. An app that decrypts ignores a `new_message` that is
  `encrypted` and takes the `e2ee_event`.
  """

  alias Dissonance.E2ee.{Event, Welcome}
  alias DissonanceWeb.{DmEvents, Endpoint}

  @doc "An item of the sequence as the apps read it. Bytes are base64."
  def event(%Event{} = e) do
    %{
      seq: e.seq,
      generation: e.generation,
      kind: e.kind,
      epoch: e.epoch,
      # nil once the message it carried was deleted.
      data: e.data && Base.encode64(e.data),
      senderId: e.sender_id,
      senderDevice: e.sender_device_id,
      messageId: e.message_id,
      # The message a "message" event created: who, when, what it replies to.
      message:
        if(e.kind == "message" and match?(%{id: _}, e.message), do: DmEvents.message(e.message)),
      insertedAt: e.inserted_at
    }
  end

  # Across instances the item also names its sender as the conversation does
  # (docs/federation.md 9.3): what the apps compare with what MLS proves, live as in pages.
  defp with_person(view, %Event{conversation_id: id, sender_id: sender}) do
    case Dissonance.Federation.Direct.naming(id) do
      %{^sender => name} ->
        Map.put(view, :senderPerson, Dissonance.Federation.Direct.person(name))

      _ ->
        view
    end
  end

  @doc "A waiting welcome as its device reads it."
  def welcome(%Welcome{} = w) do
    %{
      id: w.id,
      conversationId: w.conversation_id,
      generation: w.generation,
      # The device reads the conversation's sequence after this number.
      seq: w.seq,
      welcome: Base.encode64(w.data)
    }
  end

  @doc "An item was accepted: the apps with the conversation open get it, in order."
  def appended(%Event{} = e, author_id) do
    Endpoint.broadcast("dm:#{e.conversation_id}", "e2ee_event", with_person(event(e), e))

    # (An item another instance sent with a message this one couldn't keep has none.)
    if e.kind == "message" and e.message do
      serialized = DmEvents.message(e.message)
      Endpoint.broadcast("dm:#{e.conversation_id}", "new_message", serialized)
      DmEvents.message_sent(e.conversation_id, author_id, serialized)
    end

    :ok
  end

  @doc "Welcomes were stored: each device's person is told one is waiting."
  def welcomes(stored) do
    Enum.each(stored, fn {%Welcome{} = w, device} ->
      Endpoint.broadcast("user:#{device.user_id}", "e2ee_welcome", %{
        conversationId: w.conversation_id,
        device: device.id
      })
    end)
  end
end
