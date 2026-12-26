defmodule DissonanceWeb.AttachmentLinksController do
  @moduledoc """
  POST /api/attachments/links  `{urls: [...]}` → `{links: {given url => fresh signed link}}`

  Attachment links expire (`Dissonance.AttachmentLinks`). The apps reload a chat's latest
  messages when it is opened and after a reconnect, which brings fresh links; this route is
  for the rest: a chat left open for more than a day, older pages loaded by scrolling up. An
  app that gets 403 `link_expired` for a file asks here with the links it has.

  A fresh link is given only for a file of a message (not deleted) in a chat the person can
  read now (`Dissonance.ChatAccess`): server member for a channel, participant for a DM.
  Anything else is left out of the answer, without saying why.
  """
  use DissonanceWeb, :controller

  alias Dissonance.{AttachmentLinks, PrivateAttachments}

  @max_urls 100

  def create(conn, %{"urls" => urls}) when is_list(urls) and length(urls) <= @max_urls do
    user = conn.assigns.current_user

    wanted =
      urls
      |> Enum.filter(&(is_binary(&1) and AttachmentLinks.private?(&1)))
      |> Map.new(&{&1, AttachmentLinks.path_of(&1)})

    paths = wanted |> Map.values() |> Enum.uniq()
    readable = PrivateAttachments.readable_paths(user, paths)

    links =
      for {given, path} <- wanted, MapSet.member?(readable, path), into: %{},
        do: {given, AttachmentLinks.sign(path)}

    json(conn, %{links: links})
  end

  def create(conn, _params) do
    conn |> put_status(:bad_request) |> json(%{error: "urls must be a list of at most #{@max_urls}"})
  end
end
