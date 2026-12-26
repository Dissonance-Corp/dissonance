# Contributing to Dissonance

**Language:** issues, pull requests, commits and code comments are in
English. It doesn't have to be perfect English.

## Issues

Use the [bug or idea form](https://github.com/Dissonance-Corp/dissonance/issues/new/choose),
one subject per issue, after searching the open ones. A security problem
never goes in an issue: see [SECURITY.md](SECURITY.md).

## Before you write code

For anything bigger than a small fix, open an issue first and wait for an
answer from a maintainer, so you don't spend time on something that
won't be merged.

To run the project and its tests, see
[Getting Started](README.md#getting-started) and
[Running Tests](README.md#running-tests) in the README.

## Pull requests

- One change per pull request, on a branch from `main`.
- Titles and commits start with a prefix: `feat(desktop): …`,
  `fix(web): …`, `docs: …`, `ci: …`, `chore: …`.
- The description says what changes, what you tested and what you didn't.
  A change people can see comes with a screenshot.
- Follow the [Development Conventions](README.md#development-conventions).
  The ones that catch most people: every text on screen exists in all nine
  languages, and the page of `docs/` you change has a version in `docs/pt-BR/`.
  If you can't write a translation, say so in the pull request.
- Run the tests of the part you touched before opening it.
- Don't force-push. If there is a conflict, merge `main` into your branch.
- If an AI tool wrote part of it, that's fine, but you answer for it: read
  it, run it and be able to explain it.

The maintainers review and merge. A merge into `main` reaches a live server
within minutes, so a review can take a while.

## License

Dissonance is [AGPL-3.0-or-later](LICENSE), and what you contribute is
licensed the same way. Only send code, images and sounds you have the right
to share, and name the source and license of anything that isn't yours.
