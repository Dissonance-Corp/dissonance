# Security policy

## Reporting a problem

**Don't open a public issue or pull request for it.** Use
[**Report a vulnerability**](https://github.com/Dissonance-Corp/dissonance/security/advisories/new)
(the repository's Security tab): only the maintainers see it.

Say what someone could do with it, how to see it happen, and the version or
commit you looked at. Please give us time to release a fix before telling
anyone else.

## Where to test

Test on an instance of your own (`podman compose up`, or `./dissonance
setup`), with accounts you made. **Not on www.dissonance.com.br**, nor on
anyone else's instance: they are real people's servers and conversations.

## What gets fixes

The newest release of each: the server (`server-vX.Y.Z`) and the desktop
app (`native-vX.Y.Z`). Fixes go into the next release, not into older ones.
The older Electron desktop app is retired (0.4.2 was its last version) and
gets no fixes: installed copies keep working, but move to the native app.

## What is protected, and what isn't

[docs/security.md](docs/security.md) says what protects the server and the
users, where it is in the code, and what isn't covered yet. Federation is
experimental and off by default.
