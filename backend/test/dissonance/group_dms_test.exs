defmodule Dissonance.GroupDmsTest do
  @moduledoc """
  Group DMs, the rules in `Dissonance.DirectMessaging`: who can be added, the
  cap, who may talk, leaving, the owner, and one-to-one conversations staying as they were.
  """
  use Dissonance.DataCase, async: true

  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging
  alias Dissonance.DirectMessaging.{Conversation, DirectMessage}

  defp user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "#{name}_#{n}@example.com",
      google_sub: "#{name}_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  # Ana with `n` friends (who aren't friends with each other).
  defp ana_and_friends(n) do
    ana = user("Ana")
    friends = for i <- 1..n, do: user("Amigo #{i}")
    Enum.each(friends, &(:ok = Dissonance.DataCase.befriend(ana, &1)))
    {ana, friends}
  end

  defp ids(users), do: Enum.map(users, & &1.id)

  defp lines(conv_id),
    do:
      Repo.all(
        from m in DirectMessage, where: m.conversation_id == ^conv_id, order_by: m.inserted_at
      )

  describe "creating" do
    test "a group of the creator and two or more of their friends" do
      {ana, [bruno, carla]} = ana_and_friends(2)
      assert {:ok, conv} = DirectMessaging.create_group(ana, ids([bruno, carla]), "  Jogatina  ")
      assert conv.kind == "group" and conv.name == "Jogatina" and conv.owner_id == ana.id

      view = DirectMessaging.conversation_view(conv, bruno.id)
      assert view.kind == "group" and view.ownerId == ana.id and view.recipient == nil
      # Who has been there longest first: the creator.
      assert hd(view.members).id == ana.id
      assert Enum.sort(Enum.map(view.members, & &1.id)) == Enum.sort(ids([ana, bruno, carla]))
      refute Map.has_key?(hd(view.members), :email)
    end

    test "needs two others, all friends of the creator, and at most ten people in all" do
      {ana, friends} = ana_and_friends(10)
      stranger = user("Estranho")

      assert {:error, :too_few} = DirectMessaging.create_group(ana, ids(Enum.take(friends, 1)))
      # Yourself, repeats and ids that aren't ids don't count.
      assert {:error, :too_few} =
               DirectMessaging.create_group(ana, [ana.id, hd(friends).id, hd(friends).id, "nope"])

      assert {:error, :not_friends} =
               DirectMessaging.create_group(ana, [hd(friends).id, stranger.id])

      assert {:error, :too_many} = DirectMessaging.create_group(ana, ids(friends))
      assert {:ok, _} = DirectMessaging.create_group(ana, ids(Enum.take(friends, 9)))
    end

    test "a name longer than 64 characters is refused, and no name is fine" do
      {ana, friends} = ana_and_friends(2)

      assert {:error, %Ecto.Changeset{}} =
               DirectMessaging.create_group(ana, ids(friends), String.duplicate("a", 65))

      assert {:ok, %{name: nil}} = DirectMessaging.create_group(ana, ids(friends), "   ")
    end

    test "the same people twice make two groups, and the pair's own conversation stays apart" do
      {ana, [bruno, carla]} = ana_and_friends(2)
      {:ok, direct} = DirectMessaging.open_conversation(ana.id, bruno.id)
      {:ok, g1} = DirectMessaging.create_group(ana, ids([bruno, carla]))
      {:ok, g2} = DirectMessaging.create_group(ana, ids([bruno, carla]))
      assert g1.id != g2.id

      # Opening the DM with Bruno still finds the one-to-one conversation, not a group they share.
      assert {:ok, again} = DirectMessaging.open_conversation(bruno.id, ana.id)
      assert again.id == direct.id
    end
  end

  describe "who may talk" do
    test "every member of a group, friends with the others or not" do
      {ana, [bruno, carla]} = ana_and_friends(2)
      {:ok, conv} = DirectMessaging.create_group(ana, ids([bruno, carla]))

      # Bruno and Carla aren't friends: they couldn't open a DM, but both write in the group.
      assert {:error, :not_friends} = DirectMessaging.open_conversation(bruno.id, carla.id)
      assert DirectMessaging.can_send?(conv.id, bruno.id)
      assert DirectMessaging.can_send?(conv.id, carla.id)
      refute DirectMessaging.can_send?(conv.id, user("Fora").id)
    end

    test "a one-to-one conversation still closes when the friendship ends" do
      {ana, [bruno]} = ana_and_friends(1)
      {:ok, conv} = DirectMessaging.open_conversation(ana.id, bruno.id)
      assert DirectMessaging.can_send?(conv.id, ana.id)
      {:ok, _} = Dissonance.Blocks.block(ana, bruno.id)
      refute DirectMessaging.can_send?(conv.id, ana.id)
      refute DirectMessaging.conversation_view(conv, ana.id).canSend
    end

    test "a message in a group reaches the others, except who blocked its author" do
      {ana, [bruno, carla]} = ana_and_friends(2)
      {:ok, conv} = DirectMessaging.create_group(ana, ids([bruno, carla]), "Trio")
      {:ok, _} = Dissonance.Blocks.block(carla, bruno.id)

      assert %{kind: "group", group: "Trio", recipients: to} =
               DirectMessaging.delivery(conv.id, bruno.id)

      assert to == [ana.id]
      assert %{recipients: both} = DirectMessaging.delivery(conv.id, ana.id)
      assert Enum.sort(both) == Enum.sort(ids([bruno, carla]))

      # Without a name, a notification shows the people's names.
      {:ok, unnamed} = DirectMessaging.create_group(ana, ids([bruno, carla]))
      assert DirectMessaging.delivery(unnamed.id, ana.id).group =~ "Amigo 1"
    end
  end

  describe "adding" do
    test "a member adds friends of theirs; a line says so" do
      {ana, [bruno, carla]} = ana_and_friends(2)
      {:ok, conv} = DirectMessaging.create_group(ana, ids([bruno, carla]))
      dani = user("Dani")
      :ok = Dissonance.DataCase.befriend(bruno, dani)

      # Dani is Bruno's friend, not Ana's: Bruno can add her, Ana can't.
      assert {:error, :not_friends} = DirectMessaging.add_members(conv.id, ana, [dani.id])

      assert {:ok, %{added: added, message: line}} =
               DirectMessaging.add_members(conv.id, bruno, [dani.id, carla.id])

      assert added == [dani.id]
      assert line.kind == "member_added" and line.author_id == bruno.id
      assert line.meta == %{"users" => [%{"id" => dani.id, "name" => "Dani"}]}
      assert DirectMessaging.member?(conv.id, dani.id)

      assert {:error, :nothing_to_add} = DirectMessaging.add_members(conv.id, bruno, [dani.id])

      assert {:error, :not_a_member} =
               DirectMessaging.add_members(conv.id, user("Fora"), [dani.id])
    end

    test "never past ten people, and never to a one-to-one conversation" do
      {ana, friends} = ana_and_friends(10)
      {:ok, conv} = DirectMessaging.create_group(ana, ids(Enum.take(friends, 8)))

      assert {:error, :too_many} =
               DirectMessaging.add_members(conv.id, ana, ids(Enum.drop(friends, 8)))

      assert {:ok, _} = DirectMessaging.add_members(conv.id, ana, [Enum.at(friends, 8).id])
      assert length(DirectMessaging.list_member_ids(conv.id)) == 10

      {:ok, direct} = DirectMessaging.open_conversation(ana.id, hd(friends).id)

      assert {:error, :not_a_group} =
               DirectMessaging.add_members(direct.id, ana, [Enum.at(friends, 1).id])

      assert {:error, :not_found} =
               DirectMessaging.add_members(Ecto.UUID.generate(), ana, [hd(friends).id])

      assert {:error, :not_found} =
               DirectMessaging.add_members("not-an-id", ana, [hd(friends).id])
    end
  end

  describe "leaving and removing" do
    setup do
      {ana, [bruno, carla]} = ana_and_friends(2)
      {:ok, conv} = DirectMessaging.create_group(ana, ids([bruno, carla]))
      %{ana: ana, bruno: bruno, carla: carla, conv: conv}
    end

    test "only the owner removes someone else; the removed loses access", %{
      ana: ana,
      bruno: bruno,
      carla: carla,
      conv: conv
    } do
      assert {:error, :not_owner} = DirectMessaging.remove_member(conv.id, bruno, carla.id)

      assert {:ok, %{removed: removed, message: line}} =
               DirectMessaging.remove_member(conv.id, ana, carla.id)

      assert removed == carla.id

      assert line.kind == "member_removed" and
               line.meta["users"] == [%{"id" => carla.id, "name" => carla.display_name}]

      refute DirectMessaging.member?(conv.id, carla.id)
      refute DirectMessaging.can_send?(conv.id, carla.id)
      assert {:error, :not_a_member} = DirectMessaging.get_conversation_for_user(conv.id, carla)
      assert DirectMessaging.list_conversations(carla, groups: true) == []
      assert {:error, :not_found} = DirectMessaging.remove_member(conv.id, ana, carla.id)
    end

    test "anyone leaves; when the owner does, who has been there longest takes over", %{
      ana: ana,
      bruno: bruno,
      carla: carla,
      conv: conv
    } do
      assert {:ok, %{conversation: after_ana, message: line}} =
               DirectMessaging.remove_member(conv.id, ana, ana.id)

      assert line.kind == "member_left" and line.author_id == ana.id
      # Bruno and Carla joined right after Ana, in that order.
      assert after_ana.owner_id == bruno.id
      assert DirectMessaging.conversation_view(after_ana, carla.id).ownerId == bruno.id

      # A member who isn't the owner leaves: the owner stays.
      assert {:ok, %{conversation: after_carla}} =
               DirectMessaging.remove_member(conv.id, carla, carla.id)

      assert after_carla.owner_id == bruno.id
    end

    test "when the last person leaves, the conversation and its messages are gone", %{
      ana: ana,
      bruno: bruno,
      carla: carla,
      conv: conv
    } do
      {:ok, _} = DirectMessaging.create_message(conv.id, ana, %{content: "oi"})
      {:ok, _} = DirectMessaging.remove_member(conv.id, ana, ana.id)
      {:ok, _} = DirectMessaging.remove_member(conv.id, bruno, bruno.id)

      assert {:ok, %{conversation: nil, message: nil}} =
               DirectMessaging.remove_member(conv.id, carla, carla.id)

      assert Repo.get(Conversation, conv.id) == nil
      assert lines(conv.id) == []
    end

    test "an owner whose account is gone: who has been there longest counts as owner", %{
      ana: ana,
      bruno: bruno,
      carla: carla,
      conv: conv
    } do
      Repo.delete!(ana)
      conv = Repo.get!(Conversation, conv.id)
      assert conv.owner_id == nil
      assert DirectMessaging.conversation_view(conv, carla.id).ownerId == bruno.id
      # So Bruno, not Carla, may remove.
      assert {:error, :not_owner} = DirectMessaging.remove_member(conv.id, carla, bruno.id)
      assert {:ok, _} = DirectMessaging.remove_member(conv.id, bruno, carla.id)
    end
  end

  describe "renaming and the icon" do
    test "any member renames (a line says so) and sets an uploaded picture as the icon" do
      {ana, [bruno, carla]} = ana_and_friends(2)
      {:ok, conv} = DirectMessaging.create_group(ana, ids([bruno, carla]))

      assert {:ok, %{conversation: renamed, message: line}} =
               DirectMessaging.update_group(conv.id, bruno, %{name: "Sexta"})

      assert renamed.name == "Sexta"

      assert line.kind == "renamed" and line.meta == %{"name" => "Sexta"} and
               line.author_id == bruno.id

      # The icon alone leaves no line, and the name stays.
      assert {:ok, %{conversation: with_icon, message: nil}} =
               DirectMessaging.update_group(conv.id, carla, %{icon_url: "/uploads/abc-123.png"})

      assert with_icon.icon_url == "/uploads/abc-123.png" and with_icon.name == "Sexta"

      assert {:error, %Ecto.Changeset{}} =
               DirectMessaging.update_group(conv.id, carla, %{
                 icon_url: "https://evil.example/x.png"
               })

      assert {:error, %Ecto.Changeset{}} =
               DirectMessaging.update_group(conv.id, carla, %{name: String.duplicate("a", 65)})

      assert {:error, :not_a_member} =
               DirectMessaging.update_group(conv.id, user("Fora"), %{name: "x"})

      # Blank clears the name.
      assert {:ok, %{conversation: %{name: nil}, message: %{kind: "renamed"}}} =
               DirectMessaging.update_group(conv.id, ana, %{name: ""})
    end
  end

  describe "the list" do
    test "groups come only when asked: older apps read a list of one-to-one conversations" do
      {ana, [bruno, carla]} = ana_and_friends(2)
      {:ok, direct} = DirectMessaging.open_conversation(ana.id, bruno.id)
      {:ok, group} = DirectMessaging.create_group(ana, ids([bruno, carla]), "Trio")

      assert [only] = DirectMessaging.list_conversations(ana)

      assert only.id == direct.id and only.kind == "direct" and only.recipient.id == bruno.id and
               only.canSend

      both = DirectMessaging.list_conversations(ana, groups: true)
      assert Enum.sort(Enum.map(both, & &1.id)) == Enum.sort([direct.id, group.id])
      g = Enum.find(both, &(&1.id == group.id))
      assert g.name == "Trio" and g.recipient == nil and g.canSend and length(g.members) == 3
    end
  end
end
