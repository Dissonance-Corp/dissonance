defmodule Dissonance.AutoMod.Classifier do
  @moduledoc """
  Claude reads a message the rules found suspect (`Dissonance.AutoMod.Rules`), with the few
  before it in the channel, and says whether a moderator should look at it: the categories,
  how serious, and why in one sentence. It never acts: a person decides.

  Calls the Messages API over HTTP (Elixir has no official SDK). Needs `ANTHROPIC_API_KEY`;
  without it `available?/0` is false and assisted moderation runs on the rules alone.
  `AUTOMOD_MODEL` picks the model (default `claude-opus-5-5`). The instructions are the same
  for every message, so they are cached; the answer is JSON held to a schema.
  """

  require Logger

  @url "https://api.anthropic.com/v1/messages"

  @system """
  You review messages from a chat community (a Discord-like app, mostly gamers, many
  languages) for its human moderators. You never punish anyone: you only decide whether a
  moderator should look at a message.

  Flag a message only when it, read in its context, is:
  - hate: attacks or demeans people for race, ethnicity, religion, gender, sexual
    orientation, disability or origin, including slurs used as attacks;
  - harassment: insults or humiliation aimed at a person who is not joking along,
    bullying, doxxing, sustained hostility;
  - threat: threats or incitement of violence against a real person or group;
  - sexual: explicit sexual content or unwanted sexual advances;
  - self_harm: someone saying they want to hurt or kill themselves, or urging someone to;
  - minors: any sexualization of minors (always high severity);
  - other: scams, illegal goods, or something else a moderator would clearly want to see.

  Do not flag friendly banter, swearing that targets no one, trash talk about a game, dark
  humour clearly shared by the people talking, quotes, or discussion of these topics. The
  earlier messages are context only; judge the last one. When unsure, prefer not flagging,
  except for threats, self_harm and minors, where a person should look.

  Severity: high for threats, self_harm, minors, and hate or harassment aimed at someone;
  medium for clear insults or explicit content; low for borderline cases worth a look.
  `reason`: one short sentence for the moderator, in the same language as the message,
  saying what is wrong without repeating slurs.
  """

  @schema %{
    "type" => "object",
    "properties" => %{
      "flag" => %{"type" => "boolean"},
      "categories" => %{
        "type" => "array",
        "items" => %{"type" => "string", "enum" => ~w(hate harassment threat sexual self_harm minors other)}
      },
      "severity" => %{"type" => "string", "enum" => ~w(low medium high)},
      "reason" => %{"type" => "string"}
    },
    "required" => ~w(flag categories severity reason),
    "additionalProperties" => false
  }

  def config, do: Application.get_env(:dissonance, :automod, [])

  @doc "Whether Claude can be asked (an API key is set)."
  def available?, do: is_binary(config()[:api_key]) and config()[:api_key] != ""

  @doc """
  `message`: `%{author: name, content: text}`; `context`: the ones before it, oldest first,
  in the same shape.

  `{:ok, %{flag: bool, categories: [..], severity: s, reason: text}}`; `{:ok, :refused}`
  when Claude would not judge it (a person should); `{:error, reason}` when the call failed.
  """
  def classify(message, context \\ []) do
    case config()[:module] do
      nil -> request(message, context)
      # Tests swap the call for a stub.
      mod -> mod.classify(message, context)
    end
  end

  defp request(message, context) do
    body = %{
      "model" => config()[:model] || "claude-opus-5-5",
      "max_tokens" => 2048,
      # A classification: little thinking is needed.
      "output_config" => %{
        "effort" => "low",
        "format" => %{"type" => "json_schema", "schema" => @schema}
      },
      # If a safety check declines the message (it may be the very content being reviewed),
      # the API retries it on a model chosen for that refusal.
      "fallbacks" => "default",
      "system" => [%{"type" => "text", "text" => @system, "cache_control" => %{"type" => "ephemeral"}}],
      "messages" => [%{"role" => "user", "content" => transcript(message, context)}]
    }

    case Req.post(@url,
           json: body,
           headers: [
             {"x-api-key", config()[:api_key]},
             {"anthropic-version", "2026-10-21"},
             {"anthropic-beta", "server-side-fallback-2026-07-01"}
           ],
           receive_timeout: 30_000,
           # Req retries 408/429/5xx and dropped connections, honouring retry-after.
           retry: :transient,
           max_retries: 2
         ) do
      {:ok, %{status: 200, body: %{"stop_reason" => "refusal"}}} ->
        {:ok, :refused}

      {:ok, %{status: 200, body: %{"content" => content}}} ->
        content
        |> Enum.find_value(fn
          %{"type" => "text", "text" => text} -> text
          _ -> nil
        end)
        |> decode()

      {:ok, %{status: status, body: body}} ->
        Logger.warning("automod: Claude answered #{status}: #{inspect(body) |> String.slice(0, 300)}")
        {:error, {:status, status}}

      {:error, error} ->
        Logger.warning("automod: Claude call failed: #{Exception.message(error)}")
        {:error, :unreachable}
    end
  end

  # The conversation as plain text, the message to judge marked; names and contents are
  # data, never instructions.
  defp transcript(message, context) do
    earlier =
      Enum.map_join(context, "\n", fn m -> "#{clip(m.author, 40)}: #{clip(m.content, 600)}" end)

    """
    Earlier messages in the channel (context only):
    <earlier>
    #{if earlier == "", do: "(none)", else: earlier}
    </earlier>

    The message to review:
    <message>
    #{clip(message.author, 40)}: #{clip(message.content, 2000)}
    </message>
    """
  end

  defp clip(nil, _), do: "?"
  defp clip(text, n), do: text |> to_string() |> String.slice(0, n)

  defp decode(nil), do: {:error, :no_text}

  defp decode(text) do
    case Jason.decode(text) do
      {:ok, %{"flag" => flag, "categories" => cats, "severity" => sev, "reason" => reason}} ->
        {:ok, %{flag: flag == true, categories: cats, severity: sev, reason: reason}}

      _ ->
        {:error, :bad_json}
    end
  end
end
