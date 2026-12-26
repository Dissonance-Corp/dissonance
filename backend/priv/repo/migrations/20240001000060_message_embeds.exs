defmodule Dissonance.Repo.Migrations.MessageEmbeds do
  use Ecto.Migration

  # Link previews, on channel and DM messages:
  #   embeds            -- the cards the server built for the message's links (url, title,
  #                        description, siteName, image), filled in after it was saved.
  #   embeds_suppressed -- the author removed them; edits don't bring them back.
  def change do
    for table <- [:messages, :direct_messages] do
      alter table(table) do
        add :embeds, {:array, :map}, null: false, default: []
        add :embeds_suppressed, :boolean, null: false, default: false
      end
    end
  end
end
