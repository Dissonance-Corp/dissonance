defmodule Dissonance.Servers.Permissions do
  @moduledoc """
  Permission bitmask constants for server roles.

  Usage:
    alias Dissonance.Servers.Permissions
    Permissions.has_permission?(role.permissions, Permissions.manage_channels())
  """

  import Bitwise

  @manage_server   0b0000000001
  @manage_channels 0b0000000010
  @manage_invites  0b0000000100
  @manage_members  0b0000001000
  @delete_messages 0b0000010000
  @send_messages   0b0000100000
  @attach_files    0b0001000000
  @connect_voice   0b0010000000
  @speak_voice     0b0100000000
  @video           0b1000000000
  @manage_roles    0b10000000000
  # Add and remove soundboard sounds.
  @manage_sounds   0b100000000000
  # Add, rename and remove custom emoji.
  @manage_emojis   0b1000000000000
  # Silence someone's microphone in the server's calls, for everyone.
  @mute_members    0b10000000000000
  # Disconnect someone from the server's calls.
  @move_members    0b100000000000000

  # All permissions combined (bitwise OR of all flags)
  @all_permissions @manage_server ||| @manage_channels ||| @manage_invites |||
                   @manage_members ||| @delete_messages ||| @send_messages |||
                   @attach_files ||| @connect_voice ||| @speak_voice ||| @video |||
                   @manage_roles ||| @manage_sounds ||| @manage_emojis |||
                   @mute_members ||| @move_members

  # Default member permissions
  @default_permissions @send_messages ||| @attach_files ||| @connect_voice ||| @speak_voice

  # Acting on other people. Never on the default role (@everyone, R8): whoever holds only
  # that role ranks below everyone, so these would show on screen and do nothing.
  @moderation_permissions @manage_members ||| @delete_messages ||| @mute_members ||| @move_members

  def manage_server,       do: @manage_server
  def manage_channels,     do: @manage_channels
  def manage_invites,      do: @manage_invites
  def manage_members,      do: @manage_members
  def delete_messages,     do: @delete_messages
  def send_messages,       do: @send_messages
  def attach_files,        do: @attach_files
  def connect_voice,       do: @connect_voice
  def speak_voice,         do: @speak_voice
  def video,               do: @video
  def manage_roles,        do: @manage_roles
  def manage_sounds,       do: @manage_sounds
  def manage_emojis,       do: @manage_emojis
  def mute_members,        do: @mute_members
  def move_members,        do: @move_members
  def all_permissions,     do: @all_permissions
  def default_permissions, do: @default_permissions
  def moderation_permissions, do: @moderation_permissions

  @doc "Returns true if the bitmask grants the given permission bit."
  def has_permission?(bitmask, permission) when is_integer(bitmask) and is_integer(permission) do
    band(bitmask, permission) == permission
  end
end
