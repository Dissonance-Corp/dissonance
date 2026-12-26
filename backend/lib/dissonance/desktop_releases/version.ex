defmodule Dissonance.DesktopReleases.Version do
  @moduledoc """
  `X.Y.Z[-pre]` as a comparable value: a pre-release sorts before the plain
  version with the same numbers (`0.3.0-beta.1 < 0.3.0`).
  """

  defstruct nums: {0, 0, 0}, pre: nil

  @type t :: %__MODULE__{nums: {non_neg_integer, non_neg_integer, non_neg_integer}, pre: String.t() | nil}

  @spec parse(String.t() | nil) :: t | nil
  def parse(string) do
    case Regex.run(~r/^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.]+))?$/, string || "") do
      [_, a, b, c] -> %__MODULE__{nums: nums(a, b, c), pre: nil}
      [_, a, b, c, pre] -> %__MODULE__{nums: nums(a, b, c), pre: pre}
      _ -> nil
    end
  end

  defp nums(a, b, c), do: {String.to_integer(a), String.to_integer(b), String.to_integer(c)}

  @doc "For `Enum.sort_by/3` and `Enum.max_by/4`."
  def compare(%__MODULE__{} = a, %__MODULE__{} = b) do
    cond do
      key(a) > key(b) -> :gt
      key(a) < key(b) -> :lt
      true -> :eq
    end
  end

  defp key(v), do: {v.nums, is_nil(v.pre), v.pre}
end
