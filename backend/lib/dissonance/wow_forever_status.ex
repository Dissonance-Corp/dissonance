defmodule Dissonance.WowForeverStatus do
  @moduledoc """
  Whether the World of Warcraft: Forever servers are up, from wowforeverstatus.com
  (an unofficial tracker that reads Blizzard's official status).

  The apps ask the backend, not the site: the person's address doesn't reach a third
  party, and one cached answer serves everyone. It is shown only to those who turn it on
  (`show_wow_status`). Only known fields are kept; a status that isn't online, offline or
  degraded becomes "unknown". Cached in Redis for a minute; without Redis (CI) there is
  no cache, on purpose.
  """

  @url "https://wowforeverstatus.com/status"
  @tracker "https://worldofwarcraft.blizzard.com/en-us/forever/us/server-status"
  @user_agent "Dissonance/1.0 (+https://www.dissonance.com.br)"
  @cache_key "wowstatus:forever"
  @cache_ttl 60
  @statuses ~w(online offline degraded)
  @max_rulesets 10

  @doc "`{:ok, map}` (string keys) or `{:error, :unavailable}`."
  def fetch do
    case cache_get() do
      {:ok, data} ->
        {:ok, data}

      :miss ->
        with {:ok, body} <- get_json(),
             {:ok, data} <- normalize(body) do
          cache_put(data)
          {:ok, data}
        end
    end
  end

  @doc false
  def normalize(%{} = body) do
    rulesets =
      case body["rulesets"] do
        # The tracker lists them in no fixed order: by name, so they don't jump around.
        list when is_list(list) ->
          for(
            %{} = r <- Enum.take(list, @max_rulesets),
            name = text(r["name"]),
            name != nil,
            do: %{
              "id" => text(r["id"]) || name,
              "name" => name,
              "status" => status(r["status"])
            }
          )
          |> Enum.sort_by(& &1["name"])

        _ ->
          []
      end

    {:ok,
     %{
       "status" => status(body["status"]),
       "rulesets" => rulesets,
       "checkedAt" => checked_at(body["checkedAt"]),
       "trackerUrl" => @tracker
     }}
  end

  def normalize(_), do: {:error, :unavailable}

  defp status(value) when value in @statuses, do: value
  defp status(_), do: "unknown"

  defp text(value) when is_binary(value) do
    case value |> String.trim() |> String.slice(0, 40) do
      "" -> nil
      v -> v
    end
  end

  defp text(_), do: nil

  defp checked_at(value) when is_binary(value) do
    case DateTime.from_iso8601(value) do
      {:ok, dt, _} -> DateTime.to_iso8601(DateTime.truncate(dt, :second))
      _ -> nil
    end
  end

  defp checked_at(_), do: nil

  defp get_json do
    opts =
      Keyword.merge(
        [
          headers: [{"user-agent", @user_agent}, {"accept", "application/json"}],
          receive_timeout: 6_000,
          retry: false,
          redirect: false
        ],
        Application.get_env(:dissonance, :wow_status_http, [])
      )

    case Req.get(@url, opts) do
      {:ok, %{status: 200, body: %{} = body}} ->
        {:ok, body}

      other ->
        require Logger
        Logger.warning("WoW Forever status request failed: #{inspect(other, limit: 5)}")
        {:error, :unavailable}
    end
  end

  defp cache_get do
    with {:ok, json} when is_binary(json) <- Redix.command(:redix, ["GET", @cache_key]),
         {:ok, %{} = data} <- Jason.decode(json) do
      {:ok, data}
    else
      _ -> :miss
    end
  rescue
    _ -> :miss
  catch
    :exit, _ -> :miss
  end

  defp cache_put(data) do
    Redix.command(:redix, [
      "SET",
      @cache_key,
      Jason.encode!(data),
      "EX",
      Integer.to_string(@cache_ttl)
    ])
  rescue
    _ -> :ok
  catch
    :exit, _ -> :ok
  end
end
