defmodule DissonanceWeb.E2eeBackupController do
  @moduledoc """
  A person's backup of their end-to-end encrypted conversations (docs/e2ee.md §15,
  `Dissonance.E2ee.Backup`). Bytes travel as base64; the server reads none of them.

    * `GET /api/e2ee/backup`: `{data: null}` or `{data: {version, wrappedRoot, accountKey, records, bytes, maxBytes}}`
    * `PUT /api/e2ee/backup` `{version, wrappedRoot, accountKey}`: starts it, or stores the
      root key wrapped under a new recovery key (the records stay). `accountKey` (optional)
      is the account key's public half (docs/e2ee.md §15)
    * `DELETE /api/e2ee/backup`: turns it off, deleting everything
    * `POST /api/e2ee/backup/records` `{records: [{id, data}]}`: writes them (`data` null
      removes one). 409 `no_backup`, 413 `backup_full`
    * `GET /api/e2ee/backup/records?after=<seq>&limit=<n>`: `{records: [{id, data, seq}], hasMore}`
  """

  use DissonanceWeb, :controller

  alias Dissonance.E2ee.Backup

  plug DissonanceWeb.Throttle, :e2ee_backup when action in [:put, :write]

  def show(conn, _params) do
    case Backup.get(conn.assigns.current_user) do
      nil ->
        json(conn, %{data: nil})

      %{state: state, records: records, bytes: bytes} ->
        json(conn, %{
          data: %{
            version: state.version,
            wrappedRoot: Base.encode64(state.wrapped_root),
            accountKey: state.account_key && Base.encode64(state.account_key),
            records: records,
            bytes: bytes,
            maxBytes: Backup.max_bytes()
          }
        })
    end
  end

  def put(conn, params) do
    with {:ok, wrapped} <- decode(params["wrappedRoot"]),
         {:ok, account_key} <- decode_optional(params["accountKey"]),
         {:ok, _} <-
           Backup.put(conn.assigns.current_user, params["version"], wrapped, account_key) do
      show(conn, params)
    else
      _ -> conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid"})
    end
  end

  def delete(conn, _params) do
    :ok = Backup.delete(conn.assigns.current_user)
    send_resp(conn, :no_content, "")
  end

  def write(conn, %{"records" => records}) when is_list(records) do
    with {:ok, decoded} <- decode_records(records),
         {:ok, written} <- Backup.write(conn.assigns.current_user, decoded) do
      json(conn, %{written: written})
    else
      {:error, :no_backup} ->
        conn |> put_status(:conflict) |> json(%{error: "no_backup"})

      {:error, :full} ->
        conn
        |> put_status(:request_entity_too_large)
        |> json(%{error: "backup_full", maxBytes: Backup.max_bytes()})

      _ ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid"})
    end
  end

  def write(conn, _params),
    do: conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid"})

  def list(conn, params) do
    with {:ok, after_seq} <- non_negative(params["after"] || "0"),
         {:ok, limit} <- non_negative(params["limit"] || "500"),
         %{records: records, has_more: has_more} <-
           Backup.list(conn.assigns.current_user, after_seq, limit) do
      json(conn, %{
        records:
          Enum.map(records, &%{id: &1.record_id, data: Base.encode64(&1.data), seq: &1.seq}),
        hasMore: has_more
      })
    else
      nil -> conn |> put_status(:conflict) |> json(%{error: "no_backup"})
      _ -> conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid"})
    end
  end

  defp decode(value) when is_binary(value), do: Base.decode64(value)
  defp decode(_), do: :error

  defp decode_optional(nil), do: {:ok, nil}
  defp decode_optional(value), do: decode(value)

  defp decode_records(records) do
    Enum.reduce_while(records, {:ok, []}, fn
      %{"id" => id, "data" => nil}, {:ok, acc} ->
        {:cont, {:ok, [{id, nil} | acc]}}

      %{"id" => id, "data" => data}, {:ok, acc} ->
        case decode(data) do
          {:ok, bytes} -> {:cont, {:ok, [{id, bytes} | acc]}}
          :error -> {:halt, :error}
        end

      _, _ ->
        {:halt, :error}
    end)
    |> case do
      {:ok, list} -> {:ok, Enum.reverse(list)}
      other -> other
    end
  end

  defp non_negative(value) when is_binary(value) do
    case Integer.parse(value) do
      {n, ""} when n >= 0 -> {:ok, n}
      _ -> :error
    end
  end

  defp non_negative(_), do: :error
end
