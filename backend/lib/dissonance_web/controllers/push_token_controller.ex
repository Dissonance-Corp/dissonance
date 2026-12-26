defmodule DissonanceWeb.PushTokenController do
  @moduledoc """
  Registro do token de push do aparelho (app Android).

    POST   /api/me/push-token   {token, platform?}
    DELETE /api/me/push-token   {token}

  O token fica ligado à sessão do pedido: quando ela acaba, ele acaba (`Dissonance.Push`).
  """

  use DissonanceWeb, :controller

  alias Dissonance.Push

  def create(conn, %{"token" => token} = params) when is_binary(token) do
    session_id = Dissonance.Accounts.session_id(conn.assigns[:auth_token])

    case Push.register_token(conn.assigns.current_user, token, params["platform"] || "android", session_id) do
      {:ok, _} -> send_resp(conn, :no_content, "")
      {:error, _} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid push token"})
    end
  end

  def create(conn, _params), do: conn |> put_status(:bad_request) |> json(%{error: "token required"})

  def delete(conn, %{"token" => token}) when is_binary(token) do
    :ok = Push.delete_token(conn.assigns.current_user, token)
    send_resp(conn, :no_content, "")
  end

  def delete(conn, _params), do: conn |> put_status(:bad_request) |> json(%{error: "token required"})
end
