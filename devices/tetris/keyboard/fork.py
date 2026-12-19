# fork.py DIR RUNTIME KEYBOARD PAD LOCK: turn DIR, a copy of the plugin kit's denial_desktop, into
# tetris_desktop: Denial's reference desktop with our keyboard (KEYBOARD, tetris_keyboard.dart)
# in place of the stock panel, an opaque keyboard sheet (no blur of the app behind it), the
# keyboard's height from its Settings page, and the game controller's page (PAD,
# tetris_pad_settings.dart), and the CMF lock screen (LOCK, tetris_lock.dart). Every change must match exactly once, so a Denial update that moves the
# code stops here instead of building something half-patched.
import os, re, shutil, sys

d, runtime, keyboard, pad, lock = sys.argv[1:6]
lib = os.path.join(d, "lib")


def patch(rel, *pairs):
    p = os.path.join(d, rel)
    s = open(p).read()
    for a, b in pairs:
        n = len(re.findall(a, s, re.S | re.M))
        assert n == 1, f"{rel}: {n} matches for {a[:70]!r}"
        s = re.sub(a, lambda _: b, s, flags=re.S | re.M)
    open(p, "w").write(s)


# A package of its own, with the kit's packages found by absolute path.
patch("pubspec.yaml",
      (r"^name: denial_desktop\n", "name: tetris_desktop\n"),
      (r"^description: [^\n]*\n", "description: Custom styles for Denial on the CMF Phone 1 (keyboard, game controller, dot-matrix clocks, icons, status bar).\n"),
      (r"\n  name: Reference Desktop\n", "\n  name: CMF Styles\n"),
      (r"path: \.\./denial_clock/ui\n", f"path: {runtime}/plugins/denial_clock/ui\n"),
      (r"path: \.\./\.\./packages/denial_flutter_sdk\n", f"path: {runtime}/packages/denial_flutter_sdk\n"),
      (r"path: \.\./\.\./packages/denial_sdk\n", f"path: {runtime}/packages/denial_sdk\n"))
for f in ("pubspec.lock",):
    if os.path.exists(os.path.join(d, f)):
        os.remove(os.path.join(d, f))
os.rename(os.path.join(lib, "denial_desktop.dart"), os.path.join(lib, "tetris_desktop.dart"))
for root, _, files in os.walk(lib):
    for f in files:
        if f.endswith(".dart"):
            p = os.path.join(root, f)
            s = open(p).read()
            if "package:denial_desktop/" in s:
                open(p, "w").write(s.replace("package:denial_desktop/", "package:tetris_desktop/"))

# The keyboard: ours, fed by the same host.
osk = "lib/src/widgets/osk"
shutil.copy(keyboard, os.path.join(d, osk, "tetris_keyboard.dart"))
shutil.copy(pad, os.path.join(d, osk, "tetris_pad_settings.dart"))
patch(f"{osk}/shell_osk_host.dart",
      (r"import 'shell_osk_panel.dart';\n",
       "import 'shell_osk_panel.dart';\nimport 'tetris_keyboard.dart';\n"),
      (r"    return ShellOskPanel\(.*?\n    \);\n  \}\n\}\n",
       """    return TetrisKeyboard(
      presentation: presentation,
      onKey: (intent) {
        if (!tetrisTypeHere(intent)) sendShellOskIntent(activeBridge, intent);
      },
      onKeyDown: vibrate ? haptics.tick : null,
      showKeyPopup: osk.keyPopup,
      textInputState: activeBridge.currentTextInputState,
      textInputStates: activeBridge.textInputStates,
      predictions: activeBridge.textPredictions,
      onPredict: (word) => activeBridge.requestTextPrediction(
        serial: word.serial,
        word: word.word,
        touchX: word.touchX,
        touchY: word.touchY,
        manualCapital: word.manualCapital,
      ),
      onStripDragStart: onStripDragStart,
      onStripDragUpdate: onStripDragUpdate,
      onStripDragEnd: onStripDragEnd,
      onStripDragCancel: onStripDragCancel,
      numberRow: tetrisKeyboardNumberRow.watch(ref),
      clipboard: tetrisKeyboardClipboard.watch(ref),
      terminalRow: tetrisKeyboardTerminalRow.watch(ref),
      appId: ref.watch(
        shellControllerProvider.select((shell) {
          final id = shell.foregroundObjectId;
          return id == null ? null : shell.openAppWindowsByObjectId[id]?.appId;
        }),
      ),
    );
  }
}
"""))

# Our Settings pages, beside the ones plugins bring.
patch("lib/src/core/denial_shell.dart",
      (re.escape("import '../widgets/fingerprint_mark.dart';\n"),
       "import '../widgets/fingerprint_mark.dart';\n"
       "import '../widgets/osk/tetris_keyboard.dart' show TetrisKeyboardSettings;\n"
       "import '../widgets/osk/tetris_pad_settings.dart' show TetrisPadSettings;\n"
       "import '../widgets/lock/tetris_lock.dart' show TetrisLockSettings, TetrisStyleSettings, TetrisHomeClockSettings, TetrisPowerSettings, TetrisGesturesSettings, TetrisSoundSettings, TetrisTestsSettings, TetrisPrivacySettings, tetrisPrivacyProvider, TetrisHotspotSettings, tetrisHotspotProvider;\n"),
      (re.escape("pages: settingsPages,"),
       "pages: [const TetrisKeyboardSettings(), const TetrisPadSettings(), const TetrisStyleSettings(), const TetrisLockSettings(), const TetrisHomeClockSettings(), const TetrisPowerSettings(), const TetrisGesturesSettings(), const TetrisSoundSettings(), TetrisPrivacySettings(ref.watch(tetrisPrivacyProvider)), TetrisHotspotSettings(ref.watch(tetrisHotspotProvider), ref.watch(tetrisPrivacyProvider)), const TetrisTestsSettings(), ...settingsPages],"))

# Our quick tiles, before the ones plugins bring.
patch("lib/src/features/default_shell/default_shell_app.dart",
      (re.escape("import '../../core/denial_shell.dart';\n"),
       "import '../../core/denial_shell.dart';\n"
       "import '../../widgets/lock/tetris_lock.dart' show TetrisTorchTile, TetrisPowerTile, TetrisHotspotTile, tetrisPrivacyTilesList;\n"),
      (re.escape("quickTilesProvider.overrideWithValue(quickTiles),"),
       "quickTilesProvider.overrideWithValue([const TetrisTorchTile(), const TetrisPowerTile(), const TetrisHotspotTile(), ...tetrisPrivacyTilesList, ...quickTiles]),"))

# The keyboard layer puts the chosen height where the metrics read it, and lays the panel out
# again when it changes.
patch("lib/src/widgets/edge_panel_layer.dart",
      (re.escape("import 'osk/shell_osk_host.dart';\n"),
       "import 'osk/shell_osk_host.dart';\nimport 'osk/tetris_keyboard.dart' show tetrisKeyboardShares;\n"),
      (re.escape("  Widget build(BuildContext context, WidgetRef ref) {\n    final enabled = ref.watch("),
       "  Widget build(BuildContext context, WidgetRef ref) {\n    final shares = tetrisKeyboardShares(ref);\n"
       "    final enabled = ref.watch("),
      (re.escape("child: EdgePanelLayer(hints: hints),"),
       "child: EdgePanelLayer(key: ValueKey(shares), hints: hints),"))

# The sheet: opaque black, so the app behind it is not blurred again on every frame.
patch("lib/src/widgets/edge_panel_layer.dart",
      (r"blur: theme\.effectivePanelOpacity < 1\.0,", "blur: false,"),
      (r"color: theme\.panelColor\(context\.shellColors\.panelBackground\),",
       "color: const Color(0xFF0B0B0C),"))

# The keys' height: the share of the view chosen in Settings, without the stock cap of 338
# logical px (a quarter of this phone's screen, too low for five rows).
patch("lib/src/state/reference_shell_metrics.dart",
      (re.escape("  static const double edgePanelKeysMaxHeight = 338.0;\n"),
       "  static const double edgePanelKeysMaxHeight = 338.0;\n\n"
       "  /// The keys' share of the view, upright and on its side (the tetris keyboard's Settings).\n"
       "  static (double, double) oskShares = (0.33, 0.40);\n"),
      (re.escape("final share = landscape ? 0.40 : 0.30;\n    final keys = (viewSize.height * share).clamp(0.0, edgePanelKeysMaxHeight);"),
       "final share = landscape ? oskShares.$2 : oskShares.$1;\n    final keys = viewSize.height * share;"))
# The CMF lock screen: our face in the clock block (time, date and status layers alike, so the
# wallpaper's subject still goes over the time), and our lock glyph.
lockdir = "lib/src/widgets/lock"
shutil.copy(lock, os.path.join(d, lockdir, "tetris_lock.dart"))
patch(f"{lockdir}/lock_screen_layer.dart",
      (re.escape("import '../burn_in_shift.dart';\n"), "import '../burn_in_shift.dart';\nimport 'tetris_lock.dart';\n"))
patch(f"{lockdir}/lock_screen_background.dart",
      (re.escape("      HomeClockPart.status,\n    },\n  });\n\n  final HomeClockInfo clock;\n"),
       "      HomeClockPart.status,\n    },\n    this.face,\n  });\n\n  /// Our face in place of HomeClockWidget.\n"
       "  final Widget? face;\n  final HomeClockInfo clock;\n"),
      (re.escape("child: RepaintBoundary(\n            child: HomeClockWidget("),
       "child: RepaintBoundary(\n            child: face ?? HomeClockWidget("),
      (re.escape("        child: Icon(\n          Icons.lock_rounded,\n          size: _size,\n          color: ShellMediaColors.lightForeground,\n        ),\n"),
       "        child: TetrisLockGlyph(\n          size: _size,\n          stock: Icon(\n            Icons.lock_rounded,\n"
       "            size: _size,\n            color: ShellMediaColors.lightForeground,\n          ),\n        ),\n"))
patch(f"{lockdir}/lock_screen_pane.dart",
      (re.escape("    return _LockClockBlock(\n      clock: HomeClockInfo(\n        now: now,\n        locale: locale,\n"
                 "        power: power,\n        weather: weather,\n      ),\n"),
       "    final info = HomeClockInfo(now: now, locale: locale, power: power, weather: weather);\n"
       "    return _LockClockBlock(\n      face: desktop || tablet ? null : tetrisLockFaceFor(ref, info, parts, showSystemStatus),\n"
       "      clock: info,\n"))
# The face takes the taller block of Denial's stacked style, whatever style is chosen there.
patch(f"{lockdir}/lock_screen_pane.dart",
      (re.escape("        final face = _MobileFace.of(\n          size,\n          lockSettings,\n"),
       "        final face = _MobileFace.of(\n          size,\n          tetrisLockFace.watch(ref)\n"
       "              ? lockSettings.copyWith(clockStyle: LockClockStyle.stacked)\n              : lockSettings,\n"))
# The status bar's Wi-Fi, signal and battery in dots (Settings → Icons), Denial's glyph as fallback.
glyphs = "lib/src/widgets/shade/status_glyphs.dart"
patch(glyphs,
      (re.escape("import 'dart:math' as math;\n"),
       "import 'dart:math' as math;\n\nimport '../lock/tetris_lock.dart' show TetrisStatusGlyph;\n"),
      (re.escape("    return CustomPaint(\n      size: Size(height * _signalWidth / _grid, height),"),
       "    final stock = CustomPaint(\n      size: Size(height * _signalWidth / _grid, height),"),
      (re.escape("        level: active ? level.clamp(0, 4) : 0,\n        color: foreground,\n      ),\n    );\n"),
       "        level: active ? level.clamp(0, 4) : 0,\n        color: foreground,\n      ),\n    );\n"
       "    return active\n        ? TetrisStatusGlyph.signal(level: level.clamp(0, 4), height: height, color: foreground, stock: stock)\n"
       "        : stock;\n"),
      (re.escape("    return CustomPaint(\n      size: Size(height * _wifiWidth / _grid, height),"),
       "    final stock = CustomPaint(\n      size: Size(height * _wifiWidth / _grid, height),"),
      # Denial 0.7.4: the caller may pass the level already quantized (resolvedLevel).
      (re.escape("      painter: _WifiPainter(level: resolvedLevel, color: foreground),\n    );\n"),
       "      painter: _WifiPainter(level: resolvedLevel, color: foreground),\n    );\n"
       "    return TetrisStatusGlyph.wifi(level: resolvedLevel, height: height, color: foreground, stock: stock);\n"),
      (re.escape("    return CustomPaint(\n      size: Size(height * _batteryWidth / _grid, height),"),
       "    final stock = CustomPaint(\n      size: Size(height * _batteryWidth / _grid, height),"),
      (re.escape("            : ShellMediaColors.contrastLight,\n      ),\n    );\n"),
       "            : ShellMediaColors.contrastLight,\n      ),\n    );\n"
       "    return TetrisStatusGlyph.battery(level: level, height: height, color: foreground, fill: fill, stock: stock);\n"))
# The home clock tile: our dot face (Settings → Home clock), Denial's as fallback.
patch("lib/src/launcher/widgets/home_tiles.dart",
      (re.escape("import 'home_app_tile.dart';\n"), "import 'home_app_tile.dart';\nimport '../../widgets/lock/tetris_lock.dart' show tetrisHomeClockFor;\n"),
      (re.escape("      HomeGridItemType.clock => HomeClockWidget(\n        clock: ref.watch(homeClockProvider),\n      ),"),
       "      HomeGridItemType.clock =>\n        tetrisHomeClockFor(ref, ref.watch(homeClockProvider)) ??\n"
       "            HomeClockWidget(clock: ref.watch(homeClockProvider)),"))
# The status bar's time and percentage and the shade's clock and date in dots (Settings → Style).
patch(glyphs,
      (re.escape("show TetrisStatusGlyph;"), "show TetrisStatusGlyph, TetrisDotText;"),
      (re.escape("    return StatusCapCentred(\n      extent: metrics.iconHeight,\n      fontSize: metrics.labelSize,\n      child: Text(\n        text,"),
       "    return StatusCapCentred(\n      extent: metrics.iconHeight,\n      fontSize: metrics.labelSize,\n"
       "      child: TetrisDotText(text, height: metrics.labelSize * 0.9, color: color, stock: Text(\n        text,"),
      (re.escape("          fontFeatures: const [FontFeature.tabularFigures()],\n        ),\n      ),\n    );"),
       "          fontFeatures: const [FontFeature.tabularFigures()],\n        ),\n      )),\n    );"))
patch("lib/src/widgets/shade/status_bar.dart",
      (re.escape("import 'status_glyphs.dart';\n"), "import 'status_glyphs.dart';\nimport '../lock/tetris_lock.dart' show TetrisDotText, tetrisStatusInset;\n"),
      (re.escape("    return StatusCapCentred(\n      extent: ShadeHeaderClock.fontSize,\n      fontSize: ShadeHeaderClock.fontSize,\n      child: Text.rich("),
       "    return StatusCapCentred(\n      extent: ShadeHeaderClock.fontSize,\n      fontSize: ShadeHeaderClock.fontSize,\n"
       "      child: TetrisDotText(_cachedTime!, height: ShadeHeaderClock.fontSize * 0.9, color: widget.color, stock: Text.rich("),
      (re.escape("        style: _baseStyle.copyWith(color: widget.color),\n      ),\n    );"),
       "        style: _baseStyle.copyWith(color: widget.color),\n      )),\n    );"),
      (re.escape("    return Text(\n      _cachedDate!,"),
       "    return TetrisDotText(_cachedDate!, height: ShadeHeaderClock.dateFontSize * 0.8, color: widget.color, stock: Text(\n      _cachedDate!,"),
      (re.escape("        fontWeight: FontWeight.w500,\n      ),\n    );\n  }\n}\n\nclass _StatusCluster"),
       "        fontWeight: FontWeight.w500,\n      ),\n    ));\n  }\n}\n\nclass _StatusCluster"))
# Depth effect on or off (Settings → Lock screen (CMF)); Denial draws the subject whenever a mask exists.
patch(f"{lockdir}/lock_screen_background.dart",
      (re.escape("    // A new mask may be for this wallpaper: read the cache again.\n    final masks = ref.watch(wallpaperDepthProvider);\n"),
       "    // A new mask may be for this wallpaper: read the cache again.\n    final masks = ref.watch(wallpaperDepthProvider);\n"
       "    if (!tetrisLockDepth.watch(ref)) return const SizedBox.shrink();\n"))
# A lock wallpaper of its own (Settings → Lock screen) shows; the live wallpaper (tetris-dots) only when there is none.
patch(f"{lockdir}/lock_screen_background.dart",
      (re.escape("    final client =\n        output == null && ref.watch(mobileWallpaperClientProvider) != null;\n"),
       "    final client =\n        output == null &&\n        custom == null &&\n        ref.watch(mobileWallpaperClientProvider) != null;\n"),
      (re.escape("    // The cut belongs to the shell's picture, not to a wallpaper client's.\n    if (ref.watch(mobileWallpaperClientProvider) != null) {\n"),
       "    // The cut belongs to the shell's picture, not to a wallpaper client's.\n"
       "    if (WallpaperResource.fromPersistenceValue(settings.wallpaper) == null &&\n"
       "        ref.watch(mobileWallpaperClientProvider) != null) {\n"))
# The status bar's side margin from Settings → Style (CMF): the rounded corners clip Denial's 20.
patch("lib/src/widgets/shade/status_bar.dart",
      (re.escape("  static const double collapsedHorizontalInset = 20;\n"),
       "  static double collapsedHorizontalInset = 20;\n  final double _inset = collapsedHorizontalInset;\n"),
      (re.escape("      other.referenceScale == referenceScale;\n"),
       "      other.referenceScale == referenceScale &&\n      other._inset == _inset;\n"),
      (re.escape("  int get hashCode => Object.hash(topPadding, referenceScale);\n"),
       "  int get hashCode => Object.hash(topPadding, referenceScale, _inset);\n"),
      (re.escape("    final foreground = _statusForeground(context, ref);\n    final geometry = _StatusGeometry.of(context);\n"),
       "    final foreground = _statusForeground(context, ref);\n"
       "    _StatusGeometry.collapsedHorizontalInset = tetrisStatusInset.watch(ref);\n"
       "    final geometry = _StatusGeometry.of(context);\n"),
      (re.escape("    final dateColor = context.shellColors.textSecondary;\n    final geometry = _StatusGeometry.of(context);\n"),
       "    final dateColor = context.shellColors.textSecondary;\n"
       "    _StatusGeometry.collapsedHorizontalInset = tetrisStatusInset.watch(ref);\n"
       "    final geometry = _StatusGeometry.of(context);\n"))
# Notification pop-ups: a spring entrance and a running-out row of dots (Style (CMF) → Notification pop-ups).
patch("lib/src/widgets/notification_banner.dart",
      (re.escape("import 'dart:async';\n"),
       "import 'dart:async';\nimport 'lock/tetris_lock.dart' show TetrisBannerFx, TetrisBannerTransition, TetrisQuickReply;\n"))
# Quick replies: a Reply field under Android chat notifications (heads-up and history).
patch("lib/src/widgets/mobile_notification_card.dart",
      (re.escape("        child: widget.surfaceBuilder?.call(context, card) ?? card,\n"),
       "        child: () {\n          final replyable = TetrisQuickReply(notification: widget.notification, enabled: widget.interactive && widget.previewMode == NotificationPreviewMode.full, child: card);\n          return widget.surfaceBuilder?.call(context, replyable) ?? replyable;\n        }(),\n"))
patch("lib/src/widgets/mobile_notification_banner.dart",
      (re.escape("        transitionBuilder: (child, animation) => RepaintBoundary(\n          child: SlideTransition("),
       "        transitionBuilder: (child, animation) => RepaintBoundary(\n          child: TetrisBannerTransition(animation: animation, child: SlideTransition("),
      (re.escape("          ),\n        ),\n        child: !_ready"),
       "          )),\n        ),\n        child: !_ready"),
      (re.escape("          child: MobileNotificationCard(\n"),
       "          child: TetrisBannerFx(key: ValueKey(notification.id), timed: notification.bannerDuration != null, child: MobileNotificationCard(\n"),
      (re.escape("                : null,\n          ),\n        ),\n      ),\n    );"),
       "                : null,\n          )),\n        ),\n      ),\n    );"))

# Unlock: an accent dot seam rides the edge between lock screen and home. App launch: icons squeeze
# under the finger and spring back; a ring of dots bursts out when a window opens from one.
patch("lib/src/core/shell_secure_stage.dart",
      (re.escape("import 'dart:async' show Timer;\n"),
       "import 'dart:async' show Timer;\nimport '../widgets/lock/tetris_lock.dart' show TetrisUnlockSeam;\n"),
      (re.escape("              if (currentLockLayer != null && overLock != null) overLock!,\n"),
       "              if (currentLockLayer != null) TetrisUnlockSeam(slide: slide),\n"
       "              if (currentLockLayer != null && overLock != null) overLock!,\n"))
patch("lib/src/launcher/widgets/home_app_tile.dart",
      (re.escape("import 'home_item_icon.dart';\n"),
       "import 'home_item_icon.dart';\nimport '../../widgets/lock/tetris_lock.dart' show TetrisTilePress;\n"),
      (re.escape("      excludeSemantics: true,\n      child: Column(\n"),
       "      excludeSemantics: true,\n      child: TetrisTilePress(child: Column(\n"),
      (re.escape("        ],\n      ),\n    );\n  }\n}"),
       "        ],\n      )),\n    );\n  }\n}"),
      )
patch("lib/src/widgets/app_flight_layer.dart",
      (re.escape("import '../launcher/widgets/launcher_icon.dart';\n"),
       "import '../launcher/widgets/launcher_icon.dart';\nimport 'lock/tetris_lock.dart' show TetrisLaunchBurst;\n"),
      (re.escape("                          fadeOverlay: true,\n                        ),\n                ),\n              ),\n"),
       "                          fadeOverlay: true,\n                        ),\n                ),\n              ),\n"
       "            for (final flight in _flights)\n"
       "              if (flight.label != null && flight.hasIcon)\n"
       "                TetrisLaunchBurst(key: ObjectKey(flight), at: flight.anchor),\n"))

# Quick settings tiles: a spring press, and accent dots spark out of the tap point when one turns on.
patch("lib/src/widgets/shade/quick_settings_tiles.dart",
      (re.escape("import 'shade_reference_geometry.dart';\n"),
       "import 'shade_reference_geometry.dart';\nimport '../lock/tetris_lock.dart' show TetrisTileFx;\n"),
      (re.escape("          child: RepaintBoundary(\n            child: widget.wide\n"
                 "                ? _buildWide(off, on, radius)\n                : _buildSmall(off, on, radius),\n          ),\n"),
       "          child: TetrisTileFx(\n            active: widget.active,\n            tapAt: () => _tapAt,\n"
       "            child: RepaintBoundary(\n            child: widget.wide\n"
       "                ? _buildWide(off, on, radius)\n                : _buildSmall(off, on, radius),\n          )),\n"))

# App drawer: icons build themselves from dots each time it opens (Style (CMF) > Icons build from dots).
patch("lib/src/launcher/widgets/home_app_drawer.dart",
      (re.escape("import 'home_tiles.dart';\n"),
       "import 'home_tiles.dart';\nimport '../../widgets/lock/tetris_lock.dart' show TetrisDotBuild, tetrisDrawerOpens;\n"),
      (re.escape("    if (offstage != _offstage && mounted) {\n"),
       "    if (_offstage && !offstage) tetrisDrawerOpens.value++;\n    if (offstage != _offstage && mounted) {\n"),
      (re.escape("      child: HomeGridItemCard(item: app, allowMerge: false),\n"),
       "      child: TetrisDotBuild(\n        icon: (tile) => HomeTileMetrics.iconRectIn(Offset.zero & tile),\n"
       "        child: HomeGridItemCard(item: app, allowMerge: false),\n      ),\n"))

# Home's edit mode (long press): Wallpaper and widgets above Done.
patch("lib/src/launcher/widgets/home_page_editor.dart",
      (re.escape("import 'home_grid_page.dart';\n"),
       "import 'home_grid_page.dart';\nimport '../../widgets/lock/tetris_lock.dart' show TetrisHomeEditorPanel;\n"),
      (re.escape("                    const SizedBox(height: 10),\n                    Semantics(\n"),
       "                    const TetrisHomeEditorPanel(),\n                    const SizedBox(height: 10),\n                    Semantics(\n"))

# Home: the lock photo as home's wallpaper, its subject over the home clock (Home clock (CMF) → Photo with depth).
patch("lib/src/launcher/home_surface.dart",
      (re.escape("import 'dart:async';\n"), "import 'dart:async';\nimport '../widgets/lock/tetris_lock.dart' show TetrisHomePhoto;\n"),
      (re.escape("                CustomPaint(painter: HomeBackdropPainter(opacity: opacity)),\n"),
       "                TetrisHomePhoto(opacity: opacity),\n"
       "                CustomPaint(painter: HomeBackdropPainter(opacity: opacity)),\n"))

# Home's icons in the wallpaper's colour (Icons (CMF) → Icon colour).
patch("lib/src/launcher/widgets/home_item_icon.dart",
      (re.escape("import 'launcher_icon.dart';\n"),
       "import 'launcher_icon.dart';\nimport '../../widgets/lock/tetris_lock.dart' show TetrisIconTint;\n"),
      (re.escape("        : LauncherIcon.of(item, rasterize: rasterize);"),
       "        : TetrisIconTint(child: LauncherIcon.of(item, rasterize: rasterize));"),
      (re.escape("                    child: LauncherIcon.of(apps[index]),"),
       "                    child: TetrisIconTint(child: LauncherIcon.of(apps[index])),"))

# A soft dark band behind the status bar on home and the lock screen (Style (CMF) → Status bar shade).
patch("lib/src/widgets/shade/status_bar.dart",
      (re.escape("import 'shade_expansion_motion.dart';\n"),
       "import 'shade_expansion_motion.dart';\nimport '../lock/tetris_lock.dart' show TetrisStatusScrim;\n"),
      (re.escape("                      children: geometry.collapsedForeground(foreground),\n"),
       "                      children: [\n"
       "                        TetrisStatusScrim(\n"
       "                          show: ref.watch(referenceShellProvider.select((s) => s.foregroundWindow == null)),\n"
       "                        ),\n"
       "                        ...geometry.collapsedForeground(foreground),\n"
       "                      ],\n"))
patch(f"{lockdir}/lock_screen_pane.dart",
      (re.escape("              if (lockSettings.showSystemStatus)\n                _AmbientHidden(\n"),
       "              _AmbientHidden(opacity: _ambientHidden, child: const TetrisStatusScrim()),\n"
       "              if (lockSettings.showSystemStatus)\n                _AmbientHidden(\n"))

# Edge lights over everything (Style (CMF) → Edge light for notifications / charging).
patch("lib/src/core/denial_shell.dart",
      (re.escape("import '../widgets/mobile_screenshot_flash.dart';\n"),
       "import '../widgets/mobile_screenshot_flash.dart';\nimport '../widgets/lock/tetris_lock.dart' show TetrisAlarmRing, TetrisEdgeLights, TetrisScreenshot;\n"),
      (re.escape("            const MobileScreenshotFlash(),\n          ],\n"),
       "            const TetrisScreenshot(),\n            const TetrisEdgeLights(),\n            const TetrisAlarmRing(),\n          ],\n"))

# Quick replies: the keyboard opening for a reply field in the shade leaves the shade open.
patch("lib/src/state/reference_shell_controller.dart",
      (re.escape("import 'dart:async';\n"),
       "import 'dart:async';\nimport '../widgets/lock/tetris_lock.dart' show tetrisShadeTyping;\n"),
      (re.escape("      gesture: GestureDragPhase.idle,\n      quickSettingsVisible: false,\n      quickSettingsDragged: false,\n      quickSettingsDragActive: false,\n    );\n  }\n\n  /// Dismisses the software keyboard"),
       "      gesture: GestureDragPhase.idle,\n      quickSettingsVisible: tetrisShadeTyping && state.quickSettingsVisible,\n      quickSettingsDragged: false,\n      quickSettingsDragActive: false,\n    );\n  }\n\n  /// Dismisses the software keyboard"))

# Sound mode and per-kind volumes beside the volume capsule.
patch("lib/src/widgets/mobile_volume_hud.dart",
      (re.escape("import 'liquid/liquid.dart';\n"),
       "import 'liquid/liquid.dart';\nimport 'lock/tetris_lock.dart' show TetrisVolumeExtras;\n"),
      (re.escape("      if (mounted && _pointer == null) _motion.dismiss();\n"),
       "      if (mounted && _pointer == null && !_extrasOpen) _motion.dismiss();\n"),
      (re.escape("  bool _atLimit = false;\n"),
       "  bool _atLimit = false;\n  bool _extrasOpen = false;\n"),
      (re.escape("                onPointerCancel: (event) =>\n                    _pointerUp(event, rest, Offset.zero),\n              ),\n            ),\n          ),\n        ),\n"),
       "                onPointerCancel: (event) =>\n                    _pointerUp(event, rest, Offset.zero),\n              ),\n            ),\n          ),\n        ),\n        Positioned.fill(child: TetrisVolumeExtras(rest: rest, shown: _motion.shown, onUse: _armHide, onHold: (hold) { _extrasOpen = hold; if (hold) { _hideTimer?.cancel(); } else { _armHide(); } })),\n"))

# The Assistant's pill takes touches only inside the shell's input region: the keyboard pill's rect, mirrored left.
patch("lib/src/state/reference_input_layout_coordinator.dart",
      (re.escape("          ReferenceShellMetrics.edgePanelGestureRect(viewSize),\n"),
       "          ReferenceShellMetrics.edgePanelGestureRect(viewSize),\n"
       "          ReferenceShellMetrics.edgePanelGestureRect(viewSize).translate(\n"
       "              viewSize.width - 2 * ReferenceShellMetrics.edgePanelGestureRect(viewSize).center.dx, 0),\n"))

# The Assistant's bar: a pill at the bottom left, like the keyboard's at the bottom right; a swipe up from it opens
# the Assistant (tetris-assistant), which starts listening.
patch("lib/src/widgets/edge_panel_layer.dart",
      (re.escape("          _EdgePanelGestureTarget(pill: widget.hints),\n"),
       "          _EdgePanelGestureTarget(pill: widget.hints),\n          _TetrisAssistantTarget(pill: widget.hints),\n"),
      (re.escape("import 'package:tetris_desktop/src/state/reference_shell_controller.dart';\n"),
       "import 'dart:math' as math;\n\nimport 'package:tetris_desktop/src/state/reference_shell_controller.dart';\n"),
      (r"\Z", """

class _TetrisAssistantTarget extends ConsumerStatefulWidget {
  const _TetrisAssistantTarget({required this.pill});

  final bool pill;

  @override
  ConsumerState<_TetrisAssistantTarget> createState() => _TetrisAssistantTargetState();
}

class _TetrisAssistantTargetState extends ConsumerState<_TetrisAssistantTarget> {
  static const double _pillWidth = 48;
  double _rise = 0;

  void _open() {
    ref.read(hapticsServiceProvider).play(HapticKind.click);
    ref.read(denialBridgeProvider).launchApplication(['tetris-assistant']);
  }

  @override
  Widget build(BuildContext context) {
    final (edgePanelVisible, locked, tucked) = ref.watch(
      referenceShellProvider.select(
        (state) => (state.edgePanelVisible, state.lockLayerVisible, state.gesturePillsTucked),
      ),
    );
    final pillHidden = ref.watch(
      shellSettingsProvider.select((settings) => settings.appearance.hideGesturePills),
    );
    final size = MediaQuery.sizeOf(context);
    // The keyboard's target mirrored to the left: since Denial 0.7.5 that is its pill's own width, centred in its
    // corner (before, the whole corner).
    final keyboard = ReferenceShellMetrics.edgePanelGestureRect(size);
    final left = size.width - keyboard.right;
    final width = keyboard.width;
    if (locked || width <= 0 || left + width > ReferenceShellMetrics.gestureRect(size).left) {
      return const SizedBox.shrink();
    }
    return Positioned(
      left: left,
      bottom: ReferenceShellMetrics.gestureBottomInset,
      width: width,
      height: ReferenceShellMetrics.edgePanelGestureHeight,
      child: IgnorePointer(
        ignoring: edgePanelVisible,
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onVerticalDragStart: (_) => _rise = 0,
          onVerticalDragUpdate: (details) => _rise -= details.delta.dy,
          onVerticalDragEnd: (details) {
            if (_rise > 24 || (details.primaryVelocity ?? 0) < -300) _open();
          },
          child: !widget.pill || pillHidden || edgePanelVisible
              ? const SizedBox.expand()
              : Stack(
                  children: [
                    // In the ink of what lies behind it, sampled in a 20 px band as Denial's own pills (0.7.5).
                    Positioned(
                      left: 0,
                      bottom: ReferenceShellMetrics.gesturePillCentre -
                          ReferenceShellMetrics.gestureBottomInset -
                          10,
                      width: width,
                      height: 20,
                      child: SampledInk(
                        columns: 3,
                        fallback: context.shellColors.gesturePill,
                        builder: (context, ink, _) => Center(
                          child: SizedBox(
                            width: _pillWidth,
                            height: PillLiquid.restThickness,
                            child: GesturePillTuck(
                              tucked: tucked,
                              child: DecoratedBox(
                                decoration: BoxDecoration(
                                  color: ink,
                                  borderRadius: BorderRadius.circular(PillLiquid.restThickness / 2),
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
        ),
      ),
    );
  }
}
""")) 

# The Assistant's sheet (tetris-assistant) fills the overlay band and draws only its bottom part: no frosted card
# behind the whole band, so the app behind shows through the usual dim above the sheet.
patch("lib/src/features/mobile/mobile_system_overlay_layer.dart",
      (re.escape("    final glass =\n        theme.backdropBlurEnabled &&"),
       "    final glass =\n        overlay?.appId != 'dev.denial.tetris-assistant' &&\n        theme.backdropBlurEnabled &&"))

# The keyboard sends its keys through the compositor to the focused window; a text field of the shell itself
# (the drawer's search, a folder's name) never got them. A focused shell field now takes them here.
patch(f"{osk}/shell_osk_host.dart",
      (r"import 'package:flutter/widgets.dart';\n",
       "import 'package:flutter/services.dart';\nimport 'package:flutter/widgets.dart';\n"),
      (r"\Z", """

/// Types [intent] into the shell's own focused text field, if one has the focus; false otherwise.
bool tetrisTypeHere(ShellOskKeyIntent intent) {
  final context = FocusManager.instance.primaryFocus?.context;
  final editable = context?.findAncestorStateOfType<EditableTextState>();
  if (editable == null || !editable.mounted || editable.widget.readOnly) return false;
  final value = editable.textEditingValue;
  final selection = value.selection.isValid
      ? value.selection
      : TextSelection.collapsed(offset: value.text.length);
  var text = value.text;
  var start = selection.start;
  var end = selection.end;
  void put(String typed) {
    text = text.replaceRange(start, end, typed);
    start = end = start + typed.length;
  }

  switch (intent.action) {
    case ShellOskKeyAction.text:
      put(intent.text ?? '');
    case ShellOskKeyAction.space:
      put(' ');
    case ShellOskKeyAction.backspace:
      if (start == end && start > 0) {
        start = text.substring(0, start).characters.skipLast(1).string.length;
      }
      put('');
    case ShellOskKeyAction.replace:
      final replaced = intent.replaced ?? '';
      if (replaced.isNotEmpty && text.substring(0, start).endsWith(replaced)) {
        start -= replaced.length;
      }
      put(intent.text ?? '');
    case ShellOskKeyAction.enter:
      editable.performAction(editable.widget.textInputAction ?? TextInputAction.done);
      return true;
    case ShellOskKeyAction.key:
      // Arrows and shortcuts are for windows; a shell field ignores them.
      return true;
  }
  editable.userUpdateTextEditingValue(
    TextEditingValue(text: text, selection: TextSelection.collapsed(offset: start)),
    SelectionChangedCause.keyboard,
  );
  return true;
}
"""))

# App drawer: every installed app, not only those placed on home (with "New apps on home" off a new app got no
# place and so was nowhere), and a search field over the list.
patch("lib/src/launcher/widgets/home_app_drawer.dart",
      # Denial 0.7.4 imports material_ui (Flutter's material widgets as a package) instead of flutter/material.
      (re.escape("import 'package:material_ui/material_ui.dart';\n"),
       "import 'package:material_ui/material_ui.dart';\nimport 'package:flutter_riverpod/flutter_riverpod.dart';\n"),
      (re.escape("class HomeAppDrawer extends StatefulWidget {"), "class HomeAppDrawer extends ConsumerStatefulWidget {"),
      (re.escape("  State<HomeAppDrawer> createState() => _HomeAppDrawerState();"),
       "  ConsumerState<HomeAppDrawer> createState() => _HomeAppDrawerState();"),
      (re.escape("class _HomeAppDrawerState extends State<HomeAppDrawer> {\n"),
       """class _HomeAppDrawerState extends ConsumerState<HomeAppDrawer> {
  /// Every installed app, read each time the drawer opens.
  List<DesktopApp> _installed = const [];
  List<DesktopApp>? _sortedInstalled;
  final _search = TextEditingController();
  final _searchFocus = FocusNode();
  String _filter = '';
  String? _sortedFilter;

  Future<void> _loadInstalled() async {
    try {
      final apps = await ref.read(desktopAppsRepositoryProvider).loadApplications();
      if (mounted) setState(() => _installed = apps);
    } on Object {
      // The apps on home still show.
    }
  }

  void _clearSearch() {
    _searchFocus.unfocus();
    if (_search.text.isEmpty && _filter.isEmpty) return;
    _search.clear();
    setState(() => _filter = '');
  }

  void _launchFirst(List<HomeGridItem> apps) {
    if (apps.isEmpty) return;
    final size = MediaQuery.sizeOf(context);
    widget.onLaunch(apps.first, Rect.fromCenter(center: size.center(Offset.zero), width: 92, height: 92));
    _clearSearch();
  }

  Widget _searchField(List<HomeGridItem> apps) {
    return Material(
      type: MaterialType.transparency,
      child: TextField(
        controller: _search,
        focusNode: _searchFocus,
        onChanged: (text) => setState(() => _filter = text.trim().toLowerCase()),
        onSubmitted: (_) => _launchFirst(apps),
        // The keyboard's keys are not in this field's tap group: a key would count as a tap outside and take
        // the focus, so the letters went nowhere. The field lets go when the drawer closes or on Go.
        onTapOutside: (_) {},
        textInputAction: TextInputAction.go,
        autocorrect: false,
        enableSuggestions: false,
        style: const TextStyle(color: Colors.white, fontSize: 17),
        cursorColor: Colors.white,
        decoration: InputDecoration(
          hintText: 'Search apps',
          hintStyle: TextStyle(color: Colors.white.withValues(alpha: 0.55)),
          prefixIcon: Icon(Icons.search, color: Colors.white.withValues(alpha: 0.7)),
          suffixIcon: _filter.isEmpty
              ? null
              : IconButton(
                  icon: Icon(Icons.close, color: Colors.white.withValues(alpha: 0.7)),
                  onPressed: _clearSearch,
                ),
          filled: true,
          fillColor: Colors.white.withValues(alpha: 0.12),
          contentPadding: const EdgeInsets.symmetric(vertical: 14),
          border: OutlineInputBorder(
            borderRadius: BorderRadius.circular(28),
            borderSide: BorderSide.none,
          ),
        ),
      ),
    );
  }

"""),
      (re.escape("""    if (offstage != _offstage && mounted) {
      setState(() => _offstage = offstage);
    }"""),
       """    if (offstage != _offstage && mounted) {
      setState(() => _offstage = offstage);
      if (offstage) {
        _clearSearch();
      } else {
        _loadInstalled();
      }
    }"""),
      (re.escape("""    if (identical(_sortedSlots, widget.slots) && _sortedLocale == locale) {
      return _sortedApps;
    }
    _sortedSlots = widget.slots;
    _sortedLocale = locale;
    final names = {
      for (final app in HomeGridLayout.appsIn(widget.slots))
        app: HomeAppTile.nameOf(context, app).toLowerCase(),
    };"""),
       """    if (identical(_sortedSlots, widget.slots) &&
        _sortedLocale == locale &&
        identical(_sortedInstalled, _installed) &&
        _sortedFilter == _filter) {
      return _sortedApps;
    }
    _sortedSlots = widget.slots;
    _sortedLocale = locale;
    _sortedInstalled = _installed;
    _sortedFilter = _filter;
    final placed = HomeGridLayout.appsIn(widget.slots).toList();
    final ids = {for (final app in placed) app.id};
    final all = [
      ...placed,
      for (final app in _installed)
        if (!ids.contains('app:${app.id}')) HomeGridItem.app(app),
    ];
    final names = {
      for (final app in all) app: HomeAppTile.nameOf(context, app).toLowerCase(),
    };
    if (_filter.isNotEmpty) {
      names.removeWhere((_, name) => !name.contains(_filter));
    }"""),
      (re.escape("    widget.openness.addListener(_syncOpenness);\n    _syncTranslation();\n  }"),
       "    widget.openness.addListener(_syncOpenness);\n    _syncTranslation();\n    _searchFocus.addListener(() {\n      if (mounted) setState(() {});\n    });\n  }"),
      # The glass under the drawer is not redrawn when the keyboard comes up (it broke into steps): none while typing.
      (re.escape("                blur: theme.effectivePanelOpacity < 1.0,\n                borderRadius: BorderRadius.zero,"),
       "                blur: theme.effectivePanelOpacity < 1.0 && !_searchFocus.hasFocus,\n                borderRadius: BorderRadius.zero,"),
      (re.escape("                          color: ShellMediaColors.darkness.withValues(\n                            alpha: MobileUiMetrics.sheetDarkness,"),
       "                          color: ShellMediaColors.darkness.withValues(\n                            alpha: _searchFocus.hasFocus ? 0.92 : MobileUiMetrics.sheetDarkness,"),
      (re.escape("""    _translation.dispose();
    _scroll.dispose();"""),
       """    _translation.dispose();
    _scroll.dispose();
    _search.dispose();
    _searchFocus.dispose();"""),
      (re.escape("""                          slivers: [
                            SliverPadding(
                              padding: EdgeInsets.fromLTRB(
                                20,
                                padding.top + 72,
                                20,
                                padding.bottom + 72,
                              ),"""),
       """                          slivers: [
                            SliverPadding(
                              padding: EdgeInsets.fromLTRB(
                                20,
                                padding.top + 84,
                                20,
                                12,
                              ),
                              sliver: SliverToBoxAdapter(
                                child: _searchField(apps),
                              ),
                            ),
                            SliverPadding(
                              padding: EdgeInsets.fromLTRB(
                                20,
                                16,
                                20,
                                padding.bottom + 72,
                              ),"""))

print("forked:", d)
