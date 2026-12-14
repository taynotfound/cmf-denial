# fork.py DIR RUNTIME KEYBOARD: turn DIR, a copy of the plugin kit's denial_desktop, into
# tetris_desktop: Denial's reference desktop with our keyboard (KEYBOARD, tetris_keyboard.dart)
# in place of the stock panel, an opaque keyboard sheet (no blur of the app behind it) and room
# for the number row. Every change must match exactly once, so a Denial update that moves the
# code stops here instead of building something half-patched.
import os, re, shutil, sys

d, runtime, keyboard = sys.argv[1:4]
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
      (r"^description: [^\n]*\n", "description: Denial's reference desktop with the tetris keyboard.\n"),
      (r"\n  name: Reference Desktop\n", "\n  name: Tetris Desktop\n"),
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
patch(f"{osk}/shell_osk_host.dart",
      (r"import 'shell_osk_panel.dart';\n",
       "import 'shell_osk_panel.dart';\nimport 'tetris_keyboard.dart';\n"),
      (r"    return ShellOskPanel\(.*?\n    \);\n  \}\n\}\n",
       """    return TetrisKeyboard(
      presentation: presentation,
      onKey: (intent) => sendShellOskIntent(activeBridge, intent),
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
    );
  }
}
"""))

# The sheet: opaque black, so the app behind it is not blurred again on every frame.
patch("lib/src/widgets/edge_panel_layer.dart",
      (r"blur: theme\.effectivePanelOpacity < 1\.0,", "blur: false,"),
      (r"color: theme\.panelColor\(context\.shellColors\.panelBackground\),",
       "color: const Color(0xFF0B0B0C),"))

# Room for five rows: the keys take 37 % of a portrait view instead of 30 %.
patch("lib/src/state/reference_shell_metrics.dart",
      (r"final share = landscape \? 0\.40 : 0\.30;", "final share = landscape ? 0.40 : 0.37;"))
print("forked:", d)
