# What's new

**English** · [Português (Brasil)](pt-BR/whats-new.md)

After an update, the web and the native app show once what changed
("Novidades" in Portuguese). The profile menu opens it again.

## Adding what changed

The releases are in `frontend/src/lib/whatsNew.json`, newest first. Both
clients read that file: the native app bakes it in when it is built.

1. Add a release at the top, with the next `id` and the day it comes out,
   or add to the top one if it has not been released yet. Never change a
   release that people have already seen: they would not see the change.
2. Give it items: a `key`, a `kind` (`new` or `fix`) and the clients it is
   `on` (`web`, `desktop`).
3. Write each item's texts in `frontend/src/i18n/catalog/whatsNew.json`, as
   `whatsNew.<id>.<key>.title` and `.body`, in the nine languages. Say what
   the person can do now, not how it was made.

Tests on both sides fail if an item has no text. Only what people notice
goes in: no refactoring, no server work.

## When it shows

- Each client knows the releases it was built with, so a release shows on
  the web when the page loads the new version, and on the native app after
  it updates. Batch items into one release like the app's own releases.
- What was seen is kept per account on each device: the browser's storage
  (`dissonance-news-seen:<account>`) or the native app's `config.json`
  (`news_seen`). Seen means the window was closed.
- Someone away for long sees the latest three releases at most.
- A new account sees none: the tour shows the app as it is.
- The native app waits while a call is going on.
