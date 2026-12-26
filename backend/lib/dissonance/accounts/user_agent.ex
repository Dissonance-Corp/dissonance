defmodule Dissonance.Accounts.UserAgent do
  @moduledoc """
  What the sessions screen says about a device, from the `User-Agent` its session was
  created with: the kind (`"desktop"` app, `"mobile"` app, `"browser"`), a name ("Chrome",
  "Dissonance 0.8.3") and the system. Done here so both clients say the same thing.
  No IP lookup: where a session is from is not shown.
  """

  @doc "`%{kind, name, os}` for a user agent (nil or unknown: kind \"unknown\")."
  def describe(nil), do: %{kind: "unknown", name: nil, os: nil}

  def describe(ua) when is_binary(ua) do
    cond do
      # The native app: "dissonance-native/0.8.3 (windows)".
      m = Regex.run(~r{^dissonance-native/([\w.\-]+)(?:\s*\(([^)]+)\))?}i, ua) ->
        [_, version | rest] = m
        %{kind: "desktop", name: "Dissonance " <> version, os: os_name(List.first(rest) || "")}

      # The older Electron app.
      ua =~ "Electron/" ->
        %{kind: "desktop", name: "Dissonance (Electron)", os: os(ua)}

      # The Android app runs the web client in a WebView ("; wv)").
      ua =~ "; wv)" ->
        %{kind: "mobile", name: "Dissonance", os: "Android"}

      true ->
        %{kind: "browser", name: browser(ua), os: os(ua)}
    end
  end

  defp browser(ua) do
    cond do
      ua =~ "Edg/" -> "Edge"
      ua =~ "OPR/" -> "Opera"
      ua =~ "Firefox/" -> "Firefox"
      ua =~ "Chrome/" or ua =~ "CriOS/" -> "Chrome"
      ua =~ "Safari/" -> "Safari"
      true -> nil
    end
  end

  defp os(ua) do
    cond do
      ua =~ "Windows" -> "Windows"
      ua =~ "Android" -> "Android"
      ua =~ "iPhone" or ua =~ "iPad" -> "iOS"
      ua =~ "Mac OS X" or ua =~ "Macintosh" -> "macOS"
      ua =~ "Linux" or ua =~ "X11" -> "Linux"
      true -> nil
    end
  end

  # What Rust's std::env::consts::OS says.
  defp os_name(name) do
    case String.downcase(String.trim(name)) do
      "windows" -> "Windows"
      "macos" -> "macOS"
      "linux" -> "Linux"
      "" -> nil
      other -> other
    end
  end
end
