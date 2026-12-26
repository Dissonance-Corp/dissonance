defmodule DissonanceWeb.PlanLimit do
  @moduledoc """
  The answer when a server's hosting plan refuses something (`Dissonance.Plans`):
  403 with `{"error": "plan_limit", "limit": "members", "max": 10}`. `limit` names what was
  hit, as in `GET /api/servers/:id/plan`; `max` is null for something the plan does not
  include at all (clips, the cover).
  """

  import Plug.Conn
  import Phoenix.Controller, only: [json: 2]

  def refuse(conn, key, max), do: conn |> put_status(:forbidden) |> json(body(key, max))

  def body(key, max), do: %{error: "plan_limit", limit: Dissonance.Plans.json_key(key), max: max}
end
