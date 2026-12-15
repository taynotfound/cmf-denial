// The on-screen game controller's options (devices/tetris/pad/tetris-pad.c), a page in
// Settings → Plugins. Our desktop (tools/install-keyboard.sh) shows the page; Denial keeps the
// values in its settings document under "plugins", where tetris-pad reads them when it starts.
import 'package:flutter/widgets.dart';

import 'package:denial_flutter_sdk/plugin_settings.dart';

const tetrisPadSize = SliderOption('tetris_pad.size', initial: 100, min: 70, max: 130, step: 5, unit: ' %');
const tetrisPadOpacity = SliderOption('tetris_pad.opacity', initial: 100, min: 30, max: 100, step: 5, unit: ' %');
const tetrisPadDpadOnTop = SwitchOption('tetris_pad.dpadOnTop');
const tetrisPadDiagonals = SwitchOption('tetris_pad.diagonals', initial: true);

final class TetrisPadSettings implements ShellSettingsPage {
  const TetrisPadSettings();

  @override
  String get id => 'tetris_pad.settings';

  @override
  String title(BuildContext context) => 'Game controller (Steam Play)';

  @override
  List<SettingsRow> rows(BuildContext context) => const [
    SettingsRow(
      tetrisPadSize,
      label: 'Size',
      description: 'The sticks, d-pad and buttons. From the next start of Steam Play',
    ),
    SettingsRow(tetrisPadOpacity, label: 'Opacity', description: 'How solid the controls are drawn'),
    SettingsRow(
      tetrisPadDpadOnTop,
      label: 'D-pad above the left stick',
      description: 'For games played on the d-pad: it takes the left stick\'s place',
    ),
    SettingsRow(
      tetrisPadDiagonals,
      label: 'D-pad diagonals',
      description: 'Off: one direction at a time, as menus and grid games want',
    ),
  ];
}
