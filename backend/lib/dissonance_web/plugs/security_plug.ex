defmodule DissonanceWeb.SecurityPlug do
  @moduledoc """
  First thing a request meets: it is counted for the admin's "Ataques" tab, and refused with
  403 when an admin blocked its address (`Dissonance.Security`). Sockets check the same in
  their `connect/3`.
  """

  import Plug.Conn

  def init(opts), do: opts

  def call(conn, _opts) do
    ip = DissonanceWeb.ClientIP.get(conn)
    Dissonance.Security.request(ip)

    if Dissonance.Security.blocked?(ip) do
      Dissonance.Security.record(:blocked, ip)

      conn
      |> put_resp_content_type("application/json")
      |> send_resp(403, ~s({"error":"blocked"}))
      |> halt()
    else
      conn
    end
  end
end
