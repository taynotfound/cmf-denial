# Denial (CMF): our patch fork of Denial

Upstream Denial (github.com/denialwm/denial) with a few patches on top, rebuilt for every release
upstream publishes. Nothing is forked by hand: `patches/` holds the changes as `git format-patch`
files against the release tag, and `build.sh` applies them to whichever release the phones'
repository carries now.

- `.github/workflows/denial-cmf.yml` runs daily on GitHub's ARM runners (Arch Linux ARM container).
  It takes upstream's signed `denial` package (checked with `denial-repo-key.asc`), swaps in the
  rebuilt `deniald` and the patched plugin-kit sources (with their `kit.json` checksums), and
  publishes the result as the pacman repository `[cmf-denial]` in the release `denial-repo`.
- The package keeps upstream's name and version; its pkgrel is upstream's plus `.RUN`, so pacman
  takes it over upstream's. A new Denial release reaches the phone after the next daily run.
- A patch that no longer applies fails the run, and the phone stays on the last good build.

## On the phone

Above `[denial]` in `/etc/pacman.conf`:

```
[cmf-denial]
SigLevel = Optional TrustAll
Server = https://github.com/taynotfound/cmf-denial/releases/download/denial-repo
```

shortcut: packages are not signed (HTTPS from GitHub only, like droidloom's repo); sign them with
a repository key once others install from it.

## The patches

1. `deniald: keep saving settings after an outside edit` (denialwm/denial#428).
2. `deniald: let an output rebuild start while Flutter is drawing` (the saturation-bar freeze).
3. `Home: a switch to keep new apps in the drawer` (home editor, with the drawer on).

To change one: work on the `cmf` branch of a Denial checkout made from the release tag, then
`git format-patch vX.Y.Z..cmf -o denial-cmf/patches` again. When upstream takes a patch, delete it.
