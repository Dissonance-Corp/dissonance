defmodule Dissonance.Names do
  @moduledoc """
  Cleans names people choose (display names, server, channel and role names) before they
  are saved.

  - **Stacked accents ("Zalgo" text)**: dozens of combining marks on one letter draw far above
    and below the line, over the messages and the voice list. At most 2 are kept on each
    letter, which still allows every real accent (Vietnamese uses two).
  - **Invisible and control characters**: zero-width spaces, text-direction overrides (they
    turn a name around), the byte-order mark and control codes. The joiners emoji and some
    scripts need (U+200C, U+200D) are kept.

  Only the generic combining-mark blocks are thinned; marks of a script (Devanagari vowel
  signs, Thai tones…) are left alone. The native app thins the same blocks
  (`desktop-native/crates/dissonance/src/theme.rs`, `MARK_BLOCKS`).
  """

  import Ecto.Changeset, only: [update_change: 3]

  @max_marks 2

  @marks "\\x{0300}-\\x{036F}\\x{0483}-\\x{0489}\\x{1AB0}-\\x{1AFF}\\x{1DC0}-\\x{1DFF}\\x{20D0}-\\x{20FF}\\x{FE20}-\\x{FE2F}"
  @invisible ~r/[\x{0000}-\x{001F}\x{007F}-\x{009F}\x{200B}\x{200E}\x{200F}\x{202A}-\x{202E}\x{2060}-\x{2064}\x{2066}-\x{2069}\x{FEFF}]/u

  @doc "The maximum combining marks kept on one letter."
  def max_marks, do: @max_marks

  @doc """
  `name` without the extra stacked accents and the invisible characters, trimmed.
  Anything that is not a string is returned as is.

      iex> Dissonance.Names.tame("S\\u0301\\u0302\\u0303\\u0304ej")
      "S\\u0301\\u0302ej"
  """
  def tame(name) when is_binary(name) do
    if String.valid?(name) do
      name
      |> String.replace(@invisible, "")
      |> String.replace(leading_marks(), "")
      |> String.replace(mark_run(), "\\1")
      |> String.trim()
    else
      name
    end
  end

  def tame(name), do: name

  # A letter with more than @max_marks accents after it: the letter and its first ones.
  defp mark_run, do: ~r/([^#{@marks}][#{@marks}]{#{@max_marks}})[#{@marks}]+/u

  # Accents at the very start, with no letter to sit on.
  defp leading_marks, do: ~r/\A[#{@marks}]+/u

  @doc "Cleans `field` of the changeset with `tame/1` (only when it changes)."
  def tame_change(changeset, field), do: update_change(changeset, field, &tame/1)
end
