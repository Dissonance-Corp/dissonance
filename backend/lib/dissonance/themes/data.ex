defmodule Dissonance.Themes.Data do
  @moduledoc """
  What a theme carries, checked strictly: the apps put these colors straight into their styles
  (CSS variables on the web), so only the known tokens with `#RRGGBB` values get through, and a
  theme can't carry anything else (no CSS, no URLs).

      %{
        "colors" => %{"bg-primary" => "#1B1C20", ...},   # the design tokens (design/themes)
        "radius" => 8,                                  # corners, 0..24
        "font" => "nunito",                             # one of the fonts the apps ship
        "style" => "pixel",                             # "default", or pixel art (bevelled corners, stars, a night landscape)
        "source" => %{"hue" => 245, "chroma" => 0.03,   # the editor's generator, to edit again
                      "accentHue" => 215, "accentChroma" => 0.13},
        "overrides" => ["accent", ...]                  # tokens changed by hand after generating
      }
  """

  # The tokens of design/themes/*.json.
  @tokens ~w(bg-rail bg-column bg-field line bg-primary bg-sidebar bg-secondary bg-tertiary
             bg-surface bg-elevated bg-hover bg-active bg-card text-primary text-normal
             text-secondary text-muted text-link text-brand text-danger text-success text-warning
             brand brand-hover accent accent-hover accent-text accent-link online idle dnd
             offline danger danger-hover warning success success-hover border border-subtle
             overlay moderation el-send el-mine el-sidebar el-header)

  # The typefaces both apps ship (web `theme/fonts.ts`, native `theme::FONTS`).
  @fonts ~w(inter nunito atkinson space-grotesk jetbrains-mono)

  # How the apps draw the theme besides its colors (web `[data-theme-style]`, native `Palette::pixel`).
  @styles ~w(default pixel fantasy frost parchment)

  @source_ranges %{
    "hue" => {0, 360},
    "chroma" => {0, 0.4},
    "accentHue" => {0, 360},
    "accentChroma" => {0, 0.4}
  }

  def tokens, do: @tokens
  def fonts, do: @fonts

  @doc "`:ok`, or `{:error, why}` for anything that isn't a well-formed theme."
  def validate(%{} = data) do
    with :ok <- only_keys(data, ~w(colors radius source overrides font style)),
         :ok <- colors(data["colors"]),
         :ok <- radius(Map.get(data, "radius", 8)),
         :ok <- font(Map.get(data, "font", "inter")),
         :ok <- style(Map.get(data, "style", "default")),
         :ok <- source(Map.get(data, "source")),
         :ok <- overrides(Map.get(data, "overrides", [])) do
      :ok
    end
  end

  def validate(_), do: {:error, "must be an object"}

  @doc "Upper-case colors, a whole radius: the same theme always stores the same way."
  def normalize(%{} = data) do
    data
    |> Map.update("colors", %{}, fn colors ->
      Map.new(colors, fn {k, v} -> {k, String.upcase(v)} end)
    end)
    |> Map.update("radius", 8, &round/1)
  end

  defp only_keys(map, allowed) do
    case Map.keys(map) -- allowed do
      [] -> :ok
      extra -> {:error, "unknown fields: #{Enum.join(extra, ", ")}"}
    end
  end

  defp colors(%{} = colors) when map_size(colors) > 0 do
    cond do
      Enum.any?(Map.keys(colors), &(&1 not in @tokens)) -> {:error, "unknown color tokens"}
      Enum.all?(Map.values(colors), &hex?/1) -> :ok
      true -> {:error, "colors must be #RRGGBB"}
    end
  end

  defp colors(_), do: {:error, "colors are required"}

  defp hex?(v) when is_binary(v), do: Regex.match?(~r/\A#[0-9A-Fa-f]{6}\z/, v)
  defp hex?(_), do: false

  defp radius(r) when is_number(r) and r >= 0 and r <= 24, do: :ok
  defp radius(_), do: {:error, "radius must be 0..24"}

  defp style(s) when s in @styles, do: :ok
  defp style(_), do: {:error, "unknown style"}

  defp font(f) when f in @fonts, do: :ok
  defp font(_), do: {:error, "unknown font"}

  defp source(nil), do: :ok

  defp source(%{} = s) do
    with :ok <- only_keys(s, Map.keys(@source_ranges)) do
      if Enum.all?(s, fn {k, v} ->
           {lo, hi} = @source_ranges[k]
           is_number(v) and v >= lo and v <= hi
         end),
         do: :ok,
         else: {:error, "source out of range"}
    end
  end

  defp source(_), do: {:error, "source must be an object"}

  defp overrides(list) when is_list(list) and length(list) <= length(@tokens) do
    if Enum.all?(list, &(&1 in @tokens)), do: :ok, else: {:error, "unknown overrides"}
  end

  defp overrides(_), do: {:error, "overrides must be a list of tokens"}
end
