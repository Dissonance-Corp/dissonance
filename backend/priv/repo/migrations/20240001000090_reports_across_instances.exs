defmodule Dissonance.Repo.Migrations.ReportsAcrossInstances do
  use Ecto.Migration

  # Reports across instances (docs/federation.md section 11): a report about someone of
  # another instance can be passed on to their home's team (`passed_to`, `passed_at`); one
  # passed on from another instance says where it came from (`source_domain`,
  # `source_report_id`), and has no reporter here.
  def change do
    alter table(:reports) do
      add :source_domain, :string
      add :source_report_id, :binary_id
      add :passed_to, :string
      add :passed_at, :utc_datetime
    end

    # The same report passed on twice is one report.
    create unique_index(:reports, [:source_domain, :source_report_id],
             where: "source_domain IS NOT NULL",
             name: :reports_one_per_source
           )
  end
end
