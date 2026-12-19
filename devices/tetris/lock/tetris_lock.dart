// The CMF lock screen: a dot-matrix face for the phone's lock screen, with its own lock, battery
// and charging glyphs, and its page in Settings → Plugins. tools/install-keyboard.sh copies it
// into tetris_desktop and fork.py puts it where Denial's lock screen draws its clock block, so
// Denial's depth effect (the wallpaper's subject over the time) works with it as with its own.
// Values live in Denial's settings document under "plugins", like the keyboard's.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;
import 'dart:math' as math;

import 'package:flutter/animation.dart';
import 'package:flutter/material.dart' show Icons, InputDecoration, Material, MaterialType, TextField;
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart' show TextInputAction;
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:dbus/dbus.dart';

import 'package:denial_clock_ui/clock_face.dart' show HomeClockPart;
import 'package:denial_flutter_sdk/applications.dart' show HomeClockInfo, HomeWeatherInfo;
import 'package:denial_flutter_sdk/localization.dart' show isTwentyFourHourClock;
import 'package:denial_flutter_sdk/input.dart' show ShellInputRegion;
import 'package:denial_flutter_sdk/plugin_settings.dart';
import 'package:denial_flutter_sdk/dashboard.dart' show ShellQuickTile, QuickTileState;
import 'package:denial_flutter_sdk/system_services.dart' show HapticKind, hapticsServiceProvider, mediaPlaybackProvider, mediaPlayerServiceProvider;
import 'package:denial_flutter_sdk/state.dart' show batteryProvider, denialBridgeProvider, desktopNotificationsProvider;
import 'package:denial_flutter_sdk/platform.dart' show DenialShellAction;
import 'package:denial_flutter_sdk/settings.dart' show shellSettingsProvider;
import 'package:denial_flutter_sdk/wallpaper.dart' show wallpaperDepthProvider;
import 'package:denial_flutter_sdk/models.dart' show DesktopNotification;

import '../../state/reference_shell_controller.dart' show referenceShellProvider;
import '../mobile_screenshot_flash.dart' show MobileScreenshotFlash;

const tetrisLockFace = SwitchOption('tetris_lock.face', initial: true);
const tetrisLockLayout = ChoiceOption('tetris_lock.layout', initial: 'stacked');
const tetrisLockAlign = ChoiceOption('tetris_lock.align', initial: 'center');
const tetrisLockAccent = ChoiceOption('tetris_lock.accent', initial: 'orange');
const tetrisLockGrid = SwitchOption('tetris_lock.grid');

/// The photo wallpaper's subject over the clock (a mask wallpaper-depth cuts on the CPU).
const tetrisLockDepth = SwitchOption('tetris_lock.depth', initial: true);
const tetrisLockSize = SliderOption('tetris_lock.size', initial: 100, min: 60, max: 100, step: 5, unit: ' %');

const tetrisHomeFace = SwitchOption('tetris_home.face', initial: true);
const tetrisHomeLayout = ChoiceOption('tetris_home.layout', initial: 'line');
const tetrisHomeAlign = ChoiceOption('tetris_home.align', initial: 'center');
const tetrisHomeGrid = SwitchOption('tetris_home.grid');
const tetrisHomeSize = SliderOption('tetris_home.size', initial: 100, min: 50, max: 100, step: 5, unit: ' %');
const tetrisHomeWeather = SwitchOption('tetris_home.weather', initial: true);
const tetrisHomeMedia = SwitchOption('tetris_home.media', initial: true);
/// Home's wallpaper: the live dots (tetris-dots), the lock screen's photo with depth, or Denial's own picture
/// (Settings > Wallpaper; tetris-dots quits so the shell draws it).
const tetrisHomeWallpaper = ChoiceOption('tetris_home.wallpaper', initial: 'dots');
bool _homeLockPhoto(WidgetRef ref) => tetrisHomeWallpaper.watch(ref) == 'lock';
const tetrisHomeWidget = ChoiceOption('tetris_home.widget', initial: 'month');

/// Home's widgets under the clock, top to bottom, comma separated ('-' for none). Empty until the home editor
/// saves it: then the older Widget choice and Now playing switch say what shows.
const tetrisHomeWidgets = TextOption('tetris_home.widgets');
const _widgetNames = {
  'month': 'Month',
  'day': 'Day',
  'year': 'Year',
  'battery': 'Battery',
  'music': 'Visualiser',
  'nowplaying': 'Now playing',
};

List<String> _homeWidgets(WidgetRef ref) {
  final saved = tetrisHomeWidgets.watch(ref);
  if (saved.isEmpty) {
    final one = tetrisHomeWidget.watch(ref);
    return [if (one != 'none') one, if (tetrisHomeMedia.watch(ref)) 'nowplaying'];
  }
  return [for (final k in saved.split(',')) if (_widgetNames.containsKey(k)) k];
}

void _saveHomeWidgets(WidgetRef ref, List<String> kinds) =>
    tetrisHomeWidgets.save(ref, kinds.isEmpty ? '-' : kinds.join(','));
const tetrisLockWeather = SwitchOption('tetris_lock.weather', initial: true);
const tetrisAnimations = SwitchOption('tetris_style.animations', initial: true);
const tetrisNotifyFx = SwitchOption('tetris_style.notify_fx', initial: true);
const tetrisUnreadDots = SwitchOption('tetris_style.unread_dots', initial: true);
const tetrisDrawerBuild = SwitchOption('tetris_style.drawer_build', initial: true);
/// Read by the Weather app (devices/tetris/weather) when it opens.
const tetrisWeatherDotDigits = SwitchOption('tetris_weather.dot_digits', initial: true);
const tetrisWeatherAnimate = SwitchOption('tetris_weather.animate', initial: true);
const tetrisUnlockFx = SwitchOption('tetris_style.unlock_fx', initial: true);
/// Read by Contacts (devices/tetris/contacts) and our Calls and Messages builds (devices/tetris/apps/cmf-style.patch).
const tetrisAppsStyle = SwitchOption('tetris_apps.style', initial: true);
const tetrisAppsDots = SwitchOption('tetris_apps.dots', initial: true);
const tetrisAppsAvatars = ChoiceOption('tetris_apps.avatars', initial: 'mono');
const tetrisLaunchFx = SwitchOption('tetris_style.launch_fx', initial: true);
const tetrisTileFx = SwitchOption('tetris_style.tile_fx', initial: true);

/// App icons (devices/tetris/rice/icons.py reads it) and the status bar's glyphs as dots.
const tetrisDotIcons = SwitchOption('tetris_icons.dots', initial: true);
const tetrisDotIconGrid = ChoiceOption('tetris_icons.grid', initial: 'bold');
const tetrisIconTint = ChoiceOption('tetris_icons.tint', initial: 'accent');
const tetrisAccentMode = ChoiceOption('tetris_style.accent', initial: 'orange');
const tetrisStatusScrim = SwitchOption('tetris_style.status_scrim', initial: true);
const tetrisEdgeNotify = SwitchOption('tetris_style.edge_notify', initial: true);
const tetrisEdgeCharge = SwitchOption('tetris_style.edge_charge', initial: true);
const tetrisEdgeAssistant = SwitchOption('tetris_style.edge_assistant', initial: true);
/// Sound mode and per-kind volumes (the volume pop-up's extra buttons). Media is Denial's own volume.
const tetrisSoundMode = ChoiceOption('tetris_sound.mode', initial: 'ring');
const tetrisVolNotify = SliderOption('tetris_vol.notification', initial: 80, min: 0, max: 100);
const tetrisVolRing = SliderOption('tetris_vol.ring', initial: 80, min: 0, max: 100);
const tetrisVolAlarm = SliderOption('tetris_vol.alarm', initial: 90, min: 0, max: 100);
const tetrisVolCall = SliderOption('tetris_vol.call', initial: 80, min: 0, max: 100);
/// What a screenshot (Power + Volume Down) looks like: shrink, dots, Denial's flash, or nothing.
const tetrisShotStyle = ChoiceOption('tetris_style.screenshot', initial: 'shrink');
const tetrisQuickReply = SwitchOption('tetris_style.quick_reply', initial: true);
const tetrisNotifySound = ChoiceOption('tetris_sound.notify', initial: 'dots');
const tetrisChargeSound = ChoiceOption('tetris_sound.charge', initial: 'rise');

/// The torch's brightness (tetris-torch maps 100 % to its brightest safe code); 50 % is what it used to be fixed at.
const tetrisTorchLevel = SliderOption('tetris_torch.level', initial: 50, min: 10, max: 100, step: 10, unit: ' %');

/// The status bar's time and battery percentage and the shade's clock and date in the 5×7 dots.
const tetrisDotText = SwitchOption('tetris_style.dot_text', initial: true);

/// The status bar's distance from the screen's sides; the CMF Phone 1's rounded corners clip Denial's 20.
const tetrisStatusInset = SliderOption('tetris_style.status_inset', initial: 34, min: 12, max: 60, step: 2, unit: ' px');

const _accents = {
  'orange': Color(0xFFFF6A13),
  'white': Color(0xFFFFFFFF),
};
const _white = Color(0xFFFFFFFF);

/// The lock screen's wallpaper setting (a `file:` resource, or empty).
final _lockWallProvider = Provider<String>((ref) => ref.watch(shellSettingsProvider.select((s) => s.lockScreen.wallpaper)));

/// The lock photo's colour (see [_HomePhoto.tint]); null while loading or without a photo.
final _photoTintProvider = FutureProvider<Color?>((ref) async {
  await _HomePhoto.load(ref.watch(wallpaperDepthProvider), ref.watch(_lockWallProvider));
  return _HomePhoto.tint;
});

/// The accent every Tetris part uses: Style (CMF) → Accent colour, unless the lock clock is set to white.
Color _accentOf(WidgetRef ref) {
  if (tetrisLockAccent.watch(ref) == 'white') return _white;
  return _themeAccent(ref);
}

/// The accent without the lock clock's white: orange, or the photo's colour.
Color _themeAccent(WidgetRef ref) {
  if (tetrisAccentMode.watch(ref) != 'wallpaper') return _accents['orange']!;
  return ref.watch(_photoTintProvider).value ?? _accents['orange']!;
}

/// What Denial's own accent should be: the photo's colour in wallpaper mode, null otherwise (leave it alone).
final _wantedDenialAccent = Provider<Color?>((ref) {
  if (tetrisAccentMode.read(ref.watch(shellSettingsProvider)) != 'wallpaper') return null;
  return ref.watch(_photoTintProvider).value;
});

final class TetrisLockSettings implements ShellSettingsPage {
  const TetrisLockSettings();

  @override
  String get id => 'tetris_lock.settings';

  @override
  String title(BuildContext context) => 'Lock screen (CMF)';

  @override
  List<SettingsRow> rows(BuildContext context) => const [
    SettingsRow(tetrisLockFace, label: 'Dot-matrix lock screen', description: 'Off: Denial\'s own clock styles'),
    SettingsRow(
      tetrisLockLayout,
      label: 'Clock face',
      description: 'Digits stacked or on one line, an analog clock in dots, or the time in words',
      choices: {'stacked': 'Stacked', 'line': 'One line', 'analog': 'Analog', 'words': 'Words'},
    ),
    SettingsRow(
      tetrisLockAlign,
      label: 'Position',
      description: 'Where the time, date and battery sit',
      choices: {'center': 'Centred', 'left': 'Left'},
    ),
    SettingsRow(tetrisLockGrid, label: 'Unlit dots', description: 'The whole matrix faintly, as on a real panel'),
    SettingsRow(
      tetrisLockDepth,
      label: 'Depth effect',
      description: 'A photo wallpaper\'s subject in front of the clock. Cut out once per photo, in the background',
    ),
    SettingsRow(tetrisLockSize, label: 'Size', description: 'Of the time'),
    SettingsRow(
      tetrisLockWeather,
      label: 'Weather',
      description: 'An animated dot icon and the temperature. Needs Settings → Weather on',
    ),
  ];
}

final class TetrisStyleSettings implements ShellSettingsPage {
  const TetrisStyleSettings();

  @override
  String get id => 'tetris_icons.settings';

  @override
  String title(BuildContext context) => 'Style (CMF)';

  @override
  List<SettingsRow> rows(BuildContext context) => const [
    SettingsRow(
      tetrisLockAccent,
      label: 'Accent',
      description: 'The clocks\' date mark, charging and a low battery',
      choices: {'orange': 'Orange', 'white': 'White'},
    ),
    SettingsRow(
      tetrisDotText,
      label: 'Dot-matrix status text',
      description: 'The status bar\'s time and battery, the shade\'s clock and date',
    ),
    SettingsRow(
      tetrisStatusInset,
      label: 'Status bar side margin',
      description: 'Room between the time, the battery and the rounded screen corners. Denial: 20',
    ),
    SettingsRow(
      tetrisAccentMode,
      label: 'Accent colour',
      description: 'Orange, or a colour taken from the lock screen photo, like Material You: clocks, animations, icons '
          'and Denial\'s own accent (shade, Settings, switches) all follow it',
      choices: {'orange': 'Orange', 'wallpaper': 'From wallpaper'},
    ),
    SettingsRow(
      tetrisEdgeNotify,
      label: 'Edge light for notifications',
      description: 'The screen\'s edge breathes in the accent colour twice when a notification comes in (not in Do Not Disturb)',
    ),
    SettingsRow(
      tetrisEdgeCharge,
      label: 'Edge light for charging',
      description: 'When the charger goes in, light runs up both sides from the bottom and meets at the top',
    ),
    SettingsRow(
      tetrisEdgeAssistant,
      label: 'Edge light for the Assistant',
      description: 'When the Assistant opens, light runs up both sides like for charging',
    ),
    SettingsRow(
      tetrisShotStyle,
      label: 'Screenshot',
      description: 'Shrink: the screen shrinks into a thumbnail in the corner (tap it to look, edit or delete it, swipe it away). Dots: '
          'a wave of accent dots runs down the screen first. Flash: Denial\'s white flash',
      choices: {'shrink': 'Shrink', 'dots': 'Dots', 'flash': 'Flash', 'off': 'Off'},
    ),
    SettingsRow(
      tetrisQuickReply,
      label: 'Quick replies',
      description: 'A Reply field under Android chat notifications (not on the lock screen). Needs the Quick '
          'replies (CMF) app and tetris-reply.service (tools/install-reply.sh)',
    ),
    SettingsRow(
      tetrisNotifySound,
      label: 'Notification sound',
      description: 'Our own dot sounds (devices/tetris/rice/sounds.py); silent in Do Not Disturb, follows the volume',
      choices: {'dots': 'Dots', 'chime': 'Chime', 'cascade': 'Cascade', 'pulse': 'Pulse', 'off': 'Off'},
    ),
    SettingsRow(
      tetrisChargeSound,
      label: 'Charging sound',
      description: 'Played when the charger goes in',
      choices: {'rise': 'Rise', 'sweep': 'Sweep', 'off': 'Off'},
    ),
    SettingsRow(
      tetrisTorchLevel,
      label: 'Torch brightness',
      description: 'The Torch tile in quick settings; changes the light while it is on',
    ),
    SettingsRow(
      tetrisStatusScrim,
      label: 'Status bar shade',
      description: 'A soft dark band behind the status bar on home and the lock screen, so it reads on bright photos',
    ),
    SettingsRow(
      tetrisAnimations,
      label: 'Dot animations',
      description: 'Digits that morph each minute, a charging wave and fill, moving weather icons',
    ),
    SettingsRow(
      tetrisNotifyFx,
      label: 'Notification pop-ups',
      description: 'Pop-ups spring in, and a row of dots under each runs out until it goes',
    ),
    SettingsRow(
      tetrisDrawerBuild,
      label: 'Icons build from dots',
      description: 'Opening the app drawer, each icon fills in dot by dot, top to bottom',
    ),
    SettingsRow(
      tetrisWeatherDotDigits,
      label: 'Weather: dot-matrix temperature',
      description: 'The Weather app shows the temperature in dots; off: in the font',
    ),
    SettingsRow(
      tetrisWeatherAnimate,
      label: 'Weather: moving weather',
      description: 'Rain falls, snow drifts, the sun\'s rays twinkle and lightning flashes in the Weather app',
    ),
    SettingsRow(
      tetrisAppsStyle,
      label: 'Phone apps: CMF look',
      description: 'Contacts, Calls and Messages: plain grey avatars, the call button in the accent, the call screen '
          'centred on the caller, one contact list with the letters beside it. Off: Denial\'s own look',
    ),
    SettingsRow(
      tetrisAppsDots,
      label: 'Phone apps: dot-matrix',
      description: 'The call timer, the number on the keypad and the contact list\'s letters in dots',
    ),
    SettingsRow(
      tetrisAppsAvatars,
      label: 'Phone apps: avatars',
      description: 'For people without a photo. Colour: Denial\'s colour per person',
      choices: {'mono': 'Grey', 'accent': 'Accent', 'colour': 'Colour'},
    ),
    SettingsRow(
      tetrisUnreadDots,
      label: 'Notification dots on the clocks',
      description: 'One orange dot per app with unread notifications; a new one lands with a ripple',
    ),
    SettingsRow(
      tetrisUnlockFx,
      label: 'Unlock seam',
      description: 'A glowing row of dots rides the edge as the lock screen slides away',
    ),
    SettingsRow(
      tetrisLaunchFx,
      label: 'App launch',
      description: 'Icons squeeze under your finger and spring back; a ring of dots bursts as an app opens',
    ),
    SettingsRow(
      tetrisTileFx,
      label: 'Quick settings tiles',
      description: 'Tiles give under your finger; dots spark from where you tapped when one turns on',
    ),
    SettingsRow(
      tetrisDotIcons,
      label: 'Dot-matrix icons',
      description: 'App icons and the status bar\'s Wi-Fi, signal and battery, drawn in dots',
    ),
    SettingsRow(
      tetrisDotIconGrid,
      label: 'App icon dots',
      description: 'Bold: fewer, larger dots. Fine: more detail',
      choices: {'bold': 'Bold', 'fine': 'Fine'},
    ),
    SettingsRow(
      tetrisIconTint,
      label: 'Icon colour',
      description: 'In the accent colour (Style (CMF) → Accent colour), the tiles in a dark shade of it; or always orange',
      choices: {'accent': 'Follow accent', 'orange': 'Orange'},
    ),
  ];
}

/// Settings → Power (CMF): low power mode, applied by cmf-power.py (devices/tetris/power) as root.
const tetrisPowerOn = SwitchOption('tetris_power.on', initial: false);
const tetrisPowerAuto = ChoiceOption('tetris_power.auto', initial: 'off');
const tetrisPowerRefresh = SwitchOption('tetris_power.refresh', initial: true);
const tetrisPowerCpu = SwitchOption('tetris_power.cpu', initial: true);

final class TetrisPowerSettings implements ShellSettingsPage {
  const TetrisPowerSettings();

  @override
  String get id => 'tetris_power.settings';

  @override
  String title(BuildContext context) => 'Power (CMF)';

  @override
  List<SettingsRow> rows(BuildContext context) => const [
    SettingsRow(tetrisPowerOn, label: 'Low power mode', description: 'Also a tile in quick settings'),
    SettingsRow(
      tetrisPowerAuto,
      label: 'Turn on automatically',
      description: 'On battery at or under this level; plugging in turns it off again',
      choices: {'off': 'Never', '10': 'At 10 %', '15': 'At 15 %', '20': 'At 20 %', '30': 'At 30 %'},
    ),
    SettingsRow(
      tetrisPowerRefresh,
      label: 'Screen at 60 Hz',
      description: 'While the mode is on; the rate from Display comes back when it ends',
    ),
    SettingsRow(
      tetrisPowerCpu,
      label: 'Slower processor and graphics',
      description: 'Caps the cores at 1.4 and 1.6 GHz and the GPU at 553 MHz',
    ),
  ];
}

/// Settings → Gestures (CMF): motion gestures, run by tetris-gestures.py (devices/tetris/gestures) as a user service.
const tetrisGesturesFlip = SwitchOption('tetris_gestures.flip', initial: true);
const tetrisGesturesChop = SwitchOption('tetris_gestures.chop', initial: false);

final class TetrisGesturesSettings implements ShellSettingsPage {
  const TetrisGesturesSettings();

  @override
  String get id => 'tetris_gestures.settings';

  @override
  String title(BuildContext context) => 'Gestures (CMF)';

  @override
  List<SettingsRow> rows(BuildContext context) => const [
    SettingsRow(
      tetrisGesturesFlip,
      label: 'Face down for Do Not Disturb',
      description: 'Lay the phone on its screen for 2 s; picking it up ends it again',
    ),
    SettingsRow(
      tetrisGesturesChop,
      label: 'Chop twice for the torch',
      description: 'Two quick chops along the phone switch the torch on or off; reads the sensor 20 times a second',
    ),
  ];
}

/// Settings → Sound (CMF): cmf-power.py (devices/tetris/power, root) sets the vibration motor's gain to 0 while
/// Do Not Disturb (the Silent tile) is on, so nothing vibrates: touches, keys, notifications and calls alike.
const tetrisSoundSilentVibration = SwitchOption('tetris_sound.silent_vibration', initial: true);

final class TetrisSoundSettings implements ShellSettingsPage {
  const TetrisSoundSettings();

  @override
  String get id => 'tetris_sound.settings';

  @override
  String title(BuildContext context) => 'Sound (CMF)';

  @override
  List<SettingsRow> rows(BuildContext context) => const [
    SettingsRow(
      tetrisSoundSilentVibration,
      label: 'Silent stops all vibration',
      description: 'While Silent (Do Not Disturb) is on, the motor stays still: touches, keys, notifications and calls',
    ),
  ];
}

/// Settings → Privacy (CMF): tetris-privacy's kill switches (devices/tetris/privacy, org.tetris.Privacy1 on the
/// system bus). Each switch is a plugin option so Settings can draw it; [_Privacy] sends a change to the daemon
/// and sets the option back to what the daemon reports, so the switch shows the real state.
const _privacyClasses = [
  // class, D-Bus property, label, what off means
  ('camera', 'Camera', 'Camera', 'Off: the camera driver is detached, so no camera device exists'),
  ('microphone', 'Microphone', 'Microphone',
      'Off: the mics are powered down and locked in the sound driver (not removed: the same chip drives the '
      'speaker); calls send silence'),
  ('location', 'Location', 'Location',
      'Off: the GNSS chip\'s link is closed and its device nodes removed; cell-based location is still possible '
      'while Cellular is on'),
  ('cellular', 'Cellular', 'Cellular',
      'Off: the modem is stopped; no calls, SMS or mobile data. Turning it back on takes about 2 minutes'),
  ('wifi', 'Wifi', 'Wi-Fi',
      'Off: the radio is powered off at the driver; Denial\'s own Wi-Fi switch can\'t turn it back on while this is off'),
  ('bluetooth', 'Bluetooth', 'Bluetooth',
      'Off: the radio is powered off at the driver; Denial\'s own Bluetooth switch can\'t turn it back on while this '
      'is off'),
];
final _privacyOptions = {for (final c in _privacyClasses) c.$1: SwitchOption('tetris_privacy.${c.$1}', initial: true)};
const tetrisPrivacyTiles = SwitchOption('tetris_privacy.tiles', initial: true);

/// Per class "on", "off", "busy" or "error", and the reason per class in error. Null while the daemon can't be reached.
typedef TetrisPrivacyState = ({Map<String, String> state, Map<String, String> errors});
final tetrisPrivacyProvider = NotifierProvider<_Privacy, TetrisPrivacyState?>(_Privacy.new);

class _Privacy extends Notifier<TetrisPrivacyState?> {
  static const _iface = 'org.tetris.Privacy1';
  final _obj = DBusRemoteObject(DBusClient.system(), name: _iface, path: DBusObjectPath('/org/tetris/Privacy1'));

  @override
  TetrisPrivacyState? build() {
    final sub = _obj.propertiesChanged.listen((s) {
      if (s.propertiesInterface == _iface) unawaited(_load());
    });
    ref.onDispose(sub.cancel);
    for (final MapEntry(key: c, value: o) in _privacyOptions.entries) {
      ref.listen(shellSettingsProvider.select(o.read), (_, want) => unawaited(_want(c, want)));
    }
    unawaited(_load());
    return null;
  }

  Future<void> _load() async {
    try {
      final p = await _obj.getAllProperties(_iface);
      final now = (
        state: {for (final c in _privacyClasses) c.$1: '${p[c.$2]?.toNative() ?? ''}'},
        errors: {for (final e in ((p['Errors']?.toNative() as Map?) ?? {}).entries) '${e.key}': '${e.value}'},
      );
      state = now;
      final settings = ref.read(shellSettingsProvider);
      for (final MapEntry(key: c, value: o) in _privacyOptions.entries) {
        final s = now.state[c];
        if ((s == 'on' || s == 'off') && o.read(settings) != (s == 'on')) {
          ref.read(shellSettingsProvider.notifier).setPluginOption(o.id, s == 'on');
        }
      }
    } catch (_) {
      state = null;
    }
  }

  /// The user flipped [c]'s switch (in Settings or a tile): ask the daemon unless it is there already.
  Future<void> _want(String c, bool on) async {
    if (state == null) await _load();
    final now = state?.state[c];
    // While busy (or unreachable) the change is dropped; _load puts the switch back once the daemon reports.
    if (now == null || now == '' || now == 'busy' || now == (on ? 'on' : 'off')) return;
    try {
      await _obj.callMethod(_iface, 'Set', [DBusString(c), DBusBoolean(on)], replySignature: DBusSignature(''));
    } catch (e) {
      await _load();
      final s = state;
      if (s != null) state = (state: s.state, errors: {...s.errors, c: '$e'});
    }
  }
}

final class TetrisPrivacySettings implements ShellSettingsPage {
  const TetrisPrivacySettings(this.now);

  final TetrisPrivacyState? now;

  @override
  String get id => 'tetris_privacy.settings';

  @override
  String title(BuildContext context) => 'Privacy (CMF)';

  @override
  List<SettingsRow> rows(BuildContext context) => [
    for (final (c, _, label, off) in _privacyClasses)
      SettingsRow(
        _privacyOptions[c]!,
        label: label,
        description: switch (now?.state[c]) {
          null || '' => 'tetris-privacy is not running. $off',
          'busy' => 'Switching… $off',
          'error' => 'Failed: ${now!.errors[c] ?? 'unknown'}. $off',
          _ => off,
        },
      ),
    const SettingsRow(
      tetrisPrivacyTiles,
      label: 'Quick settings tiles',
      description: 'Camera, Microphone and Location tiles in quick settings',
    ),
  ];
}

/// Settings → Hotspot (CMF): a Wi-Fi access point beside the phone's own Wi-Fi, as NetworkManager's connection
/// `tetris-hotspot` on ap0 (mode ap, ipv4 shared: NM runs dnsmasq and the NAT out of the default route, so mobile
/// data, or the phone's Wi-Fi while that is connected). The shell makes and edits the connection as tay (polkit:
/// settings.modify.system for local wheel users); ap0 needs root, so start and stop go to tetris-hotspot
/// (devices/tetris/hotspot, /run/tetris-hotspot.sock). NM keeps name, password and band; the options mirror them so
/// Settings can show and edit them.
const tetrisHotspotOn = SwitchOption('tetris_hotspot.on');
const tetrisHotspotName = TextOption('tetris_hotspot.name', initial: 'CMF Phone 1');
const tetrisHotspotPassword = TextOption('tetris_hotspot.password');
const tetrisHotspotBand = ChoiceOption('tetris_hotspot.band', initial: 'bg');

/// "on", "off", "busy" or "error" (why in [error]), and the devices joined. Null until NetworkManager answered.
typedef TetrisHotspotState = ({String state, int devices, String error});
final tetrisHotspotProvider = NotifierProvider<_Hotspot, TetrisHotspotState?>(_Hotspot.new);

class _Hotspot extends Notifier<TetrisHotspotState?> {
  static const _con = 'tetris-hotspot';
  Timer? _poll;

  @override
  TetrisHotspotState? build() {
    ref.listen(shellSettingsProvider.select(tetrisHotspotOn.read), (_, on) => unawaited(_switch(on)));
    for (final o in [tetrisHotspotName, tetrisHotspotPassword, tetrisHotspotBand]) {
      ref.listen(shellSettingsProvider.select(o.read), (_, _) => unawaited(_apply()));
    }
    ref.onDispose(() => _poll?.cancel());
    unawaited(_load());
    return null;
  }

  static Future<ProcessResult> _nmcli(List<String> args) =>
      Process.run('nmcli', ['-w', '40', ...args]).timeout(const Duration(seconds: 45));

  static String _why(ProcessResult r) => '${r.stderr}'.trim().replaceFirst(RegExp(r'^Error: '), '');

  /// "start" or "stop" to the root helper; its answer ("ok" or why not).
  static Future<String> _ask(String word) async {
    try {
      final socket = await Socket.connect(
        InternetAddress('/run/tetris-hotspot.sock', type: InternetAddressType.unix),
        0,
        timeout: const Duration(seconds: 2),
      );
      socket.write('$word\n');
      await socket.flush();
      final reply = await utf8.decoder.bind(socket).join().timeout(const Duration(seconds: 80));
      socket.destroy();
      return reply.trim().isEmpty ? 'no answer from tetris-hotspot' : reply.trim();
    } catch (e) {
      return 'tetris-hotspot is not running ($e)';
    }
  }

  void _set(String s, {String error = '', int? devices}) =>
      state = (state: s, devices: devices ?? state?.devices ?? 0, error: error);

  /// Name, password and band from NM, made with a random password the first time.
  Future<List<String>?> _saved() async {
    final r = await _nmcli(['-s', '-g', '802-11-wireless.ssid,802-11-wireless-security.psk,802-11-wireless.band', 'c', 'show', _con]);
    // 10: no such connection. One add even when _load and _apply both get here.
    if (r.exitCode == 10) return _adding ??= _add();
    if (r.exitCode != 0) {
      _set('error', error: _why(r));
      return null;
    }
    // -g puts each field on its own line, with ':' and '\' escaped.
    final v = '${r.stdout}'.trimRight().split('\n').map((l) => l.replaceAllMapped(RegExp(r'\\(.)'), (m) => m[1]!)).toList();
    return v.length == 3 ? v : null;
  }

  Future<List<String>?>? _adding;

  Future<List<String>?> _add() async {
    // 12 letters and digits without look-alikes: about 60 bits.
    const abc = 'abcdefghijkmnpqrstuvwxyz23456789';
    final rnd = math.Random.secure();
    final pw = String.fromCharCodes([for (var i = 0; i < 12; i++) abc.codeUnitAt(rnd.nextInt(abc.length))]);
    final add = await _nmcli([
      'c', 'add', 'type', 'wifi', 'ifname', 'ap0', 'con-name', _con, 'autoconnect', 'no',
      'ssid', tetrisHotspotName.read(ref.read(shellSettingsProvider)), '802-11-wireless.mode', 'ap',
      '802-11-wireless.band', 'bg', 'ipv4.method', 'shared', 'ipv6.method', 'ignore',
      'wifi-sec.key-mgmt', 'wpa-psk', 'wifi-sec.psk', pw,
    ]);
    _adding = null;
    if (add.exitCode == 0) return _saved();
    _set('error', error: _why(add));
    return null;
  }

  Future<void> _load() async {
    try {
      final saved = await _saved();
      if (saved == null) return;
      final settings = ref.read(shellSettingsProvider);
      final n = ref.read(shellSettingsProvider.notifier);
      for (final (o, v) in [(tetrisHotspotName, saved[0]), (tetrisHotspotPassword, saved[1]), (tetrisHotspotBand, saved[2])]) {
        if (o.read(settings) != v) n.setPluginOption(o.id, v);
      }
      final a = await _nmcli(['-g', 'GENERAL.STATE', 'c', 'show', _con]);
      final s = '${a.stdout}'.trim();
      var devices = 0;
      if (s == 'activated') {
        final st = await Process.run('iw', ['dev', 'ap0', 'station', 'dump']);
        devices = RegExp(r'^Station ', multiLine: true).allMatches('${st.stdout}').length;
      }
      if (state?.state == 'error' && s.isEmpty) return; // keep showing why it failed
      _set(s == 'activated' ? 'on' : (s.isEmpty ? 'off' : 'busy'), devices: devices);
      final on = s.isNotEmpty;
      if (tetrisHotspotOn.read(ref.read(shellSettingsProvider)) != on) n.setPluginOption(tetrisHotspotOn.id, on);
      // Only while on: to count devices and to see it end (Privacy's Wi-Fi switch, or NM).
      _poll?.cancel();
      _poll = on ? Timer(const Duration(seconds: 5), () => unawaited(_load())) : null;
    } catch (e) {
      _set('error', error: '$e');
    }
  }

  /// The switch (page or tile) moved. While busy the flip is dropped; _load puts the switch back.
  Future<void> _switch(bool on) async {
    final s = state?.state;
    if (s == 'busy' || s == (on ? 'on' : 'off') || (!on && s == 'error')) return;
    if (on && ref.read(tetrisPrivacyProvider)?.state['wifi'] == 'off') return _fail('Wi-Fi is off in Privacy (CMF)');
    _set('busy');
    final r = await _ask(on ? 'start' : 'stop');
    if (r != 'ok') return _fail(r);
    await _load();
  }

  void _fail(String why) {
    _set('error', error: why);
    ref.read(shellSettingsProvider.notifier).setPluginOption(tetrisHotspotOn.id, false);
  }

  /// Name, password or band changed in Settings: into NM, and the hotspot restarted with them if it is on.
  Future<void> _apply() async {
    final settings = ref.read(shellSettingsProvider);
    final saved = await _saved();
    if (saved == null) return;
    final want = [tetrisHotspotName.read(settings), tetrisHotspotPassword.read(settings), tetrisHotspotBand.read(settings)];
    if (want[0] == saved[0] && want[1] == saved[1] && want[2] == saved[2]) return;
    final r = await _nmcli(['c', 'modify', _con, '802-11-wireless.ssid', want[0], 'wifi-sec.psk', want[1],
        '802-11-wireless.band', want[2]]);
    if (r.exitCode != 0) {
      // NM refuses e.g. a password under 8 characters; the options go back to what NM has.
      _set('error', error: _why(r));
      final n = ref.read(shellSettingsProvider.notifier);
      n.setPluginOption(tetrisHotspotName.id, saved[0]);
      n.setPluginOption(tetrisHotspotPassword.id, saved[1]);
      n.setPluginOption(tetrisHotspotBand.id, saved[2]);
      return;
    }
    if (state?.state == 'on') {
      _set('busy');
      final up = await _nmcli(['c', 'up', _con]);
      if (up.exitCode != 0) _set('error', error: _why(up));
    }
    await _load();
  }
}

final class TetrisHotspotSettings implements ShellSettingsPage {
  const TetrisHotspotSettings(this.now, this.privacy);

  final TetrisHotspotState? now;
  final TetrisPrivacyState? privacy;

  @override
  String get id => 'tetris_hotspot.settings';

  @override
  String title(BuildContext context) => 'Hotspot (CMF)';

  @override
  List<SettingsRow> rows(BuildContext context) {
    final p = privacy?.state;
    final what = [
      if (p?['wifi'] == 'off') 'Wi-Fi is off in Privacy (CMF): no hotspot.',
      if (p?['cellular'] == 'off') 'Cellular is off in Privacy (CMF): no mobile data to share.',
      'Shares the phone\'s connection (mobile data, or its Wi-Fi while that is connected) with up to 16 devices. '
          'The phone stays on its own Wi-Fi; turning the hotspot off restarts Wi-Fi (about 10 s). Also a tile in '
          'quick settings',
    ].join(' ');
    final n = now?.devices ?? 0;
    return [
      SettingsRow(
        tetrisHotspotOn,
        label: 'Hotspot',
        description: switch (now?.state) {
          null => 'NetworkManager has not answered yet. $what',
          'busy' => 'Switching… $what',
          'error' => 'Failed: ${now!.error}. $what',
          'on' => '${n == 1 ? '1 device' : '$n devices'} connected. $what',
          _ => what,
        },
      ),
      const SettingsRow(tetrisHotspotName, label: 'Network name'),
      const SettingsRow(tetrisHotspotPassword, label: 'Password', description: 'WPA2, 8 to 63 characters'),
      const SettingsRow(
        tetrisHotspotBand,
        label: 'Band',
        description: '2.4 GHz reaches further and every device has it; 5 GHz is faster',
        choices: {'bg': '2.4 GHz', 'a': '5 GHz'},
      ),
    ];
  }
}

/// Settings → Tests (CMF): hardware tests that run in the background (devices/tetris/tests, cmf-tests.path).
const tetrisTestGps = SwitchOption('tetris_tests.gps', initial: false);

final class TetrisTestsSettings implements ShellSettingsPage {
  const TetrisTestsSettings();

  @override
  String get id => 'tetris_tests.settings';

  @override
  String title(BuildContext context) => 'Tests (CMF)';

  @override
  List<SettingsRow> rows(BuildContext context) => const [
    SettingsRow(
      tetrisTestGps,
      label: 'GPS test',
      description: 'Take the phone outside and walk around. A notification shows satellites, the first fix and how '
          'far you moved. Stops after an hour',
    ),
  ];
}

final class TetrisHomeClockSettings implements ShellSettingsPage {
  const TetrisHomeClockSettings();

  @override
  String get id => 'tetris_home.settings';

  @override
  String title(BuildContext context) => 'Home clock (CMF)';

  @override
  List<SettingsRow> rows(BuildContext context) => const [
    SettingsRow(tetrisHomeFace, label: 'Dot-matrix clock', description: 'Off: Denial\'s own home clock'),
    SettingsRow(
      tetrisHomeLayout,
      label: 'Clock face',
      description: 'Digits on one line or stacked, an analog clock in dots, or the time in words',
      choices: {'line': 'One line', 'stacked': 'Stacked', 'analog': 'Analog', 'words': 'Words'},
    ),
    SettingsRow(
      tetrisHomeAlign,
      label: 'Position',
      description: 'Where the time, date and battery sit in the clock\'s tile',
      choices: {'center': 'Centred', 'left': 'Left'},
    ),
    SettingsRow(tetrisHomeGrid, label: 'Unlit dots', description: 'The whole matrix faintly'),
    SettingsRow(tetrisHomeSize, label: 'Size', description: 'Of the time'),
    SettingsRow(
      tetrisHomeWeather,
      label: 'Weather',
      description: 'An animated dot icon and the temperature. Needs Settings → Weather on',
    ),
    SettingsRow(
      tetrisHomeWallpaper,
      label: 'Wallpaper',
      description: 'Live dots; the lock screen photo, its subject in front of the clock (Depth effect on); '
          'or the picture chosen in Settings > Wallpaper and style > Wallpaper',
      choices: {'dots': 'Live dots', 'lock': 'Lock photo', 'picture': 'Picture'},
    ),
    SettingsRow(
      tetrisHomeWidget,
      label: 'Widget',
      description: 'A dot widget under the clock: this month, today in quarter hours, the year in days, the battery, '
          'or a visualiser while music plays',
      choices: {'month': 'Month', 'day': 'Day', 'year': 'Year', 'battery': 'Battery', 'music': 'Music', 'none': 'None'},
    ),
    SettingsRow(
      tetrisHomeMedia,
      label: 'Now playing',
      description: 'The playing song under the clock. Tap: play or pause. Hold: next song',
    ),
  ];
}

/// The home clock tile: our face, or null for Denial's.
Widget? tetrisHomeClockFor(WidgetRef ref, HomeClockInfo clock) {
  if (!tetrisHomeFace.watch(ref)) return null;
  final face = TetrisLockFace(
    clock: clock,
    parts: const {HomeClockPart.time, HomeClockPart.date, HomeClockPart.status},
    showStatus: true,
    stacked: tetrisHomeLayout.watch(ref) == 'stacked',
    style: tetrisHomeLayout.watch(ref),
    centered: tetrisHomeAlign.watch(ref) != 'left',
    accent: _accentOf(ref),
    grid: tetrisHomeGrid.watch(ref),
    size: tetrisHomeSize.watch(ref) / 100,
    widthShare: 0.6,
    top: 0.11,
    weather: tetrisHomeWeather.watch(ref) ? _shown(clock.weather) : null,
    animate: tetrisAnimations.watch(ref),  unread: _unread(ref),
  );
  final depth = _homeLockPhoto(ref) && tetrisLockDepth.watch(ref);
  final withDepth = depth ? Stack(children: [Positioned.fill(child: face), const Positioned.fill(child: _HomeSubject())]) : face;
  final accent = _accentOf(ref);
  final widgets = _homeWidgets(ref);
  if (widgets.isEmpty) return withDepth;
  return Column(
    children: [
      Expanded(child: withDepth),
      for (final kind in widgets)
        kind == 'nowplaying'
            ? _TetrisNowPlaying(key: ValueKey(kind), accent: accent)
            : _TetrisHomeWidget(key: ValueKey(kind), kind: kind, accent: accent, animate: tetrisAnimations.watch(ref)),
    ],
  );
}

/// A loop that plays for 12 s, then stops: each frame redraws the whole shell (about 3 % CPU per
/// frame a second here), so idle loops running forever made the phone lag. The widget restarts it.
Timer _burst(Duration period, void Function(Timer) tick) {
  final ticks = 12000 ~/ period.inMilliseconds;
  return Timer.periodic(period, (t) {
    if (t.tick > ticks) {
      t.cancel();
      return;
    }
    tick(t);
  });
}

/// The dot widget under the home clock (Home clock (CMF) → Widget). Each cell of [_WidgetDots] is
/// 0 none, 1 faint, 2 dim, 3 white, 4 accent.
class _TetrisHomeWidget extends ConsumerStatefulWidget {
  const _TetrisHomeWidget({super.key, required this.kind, required this.accent, required this.animate});

  final String kind;
  final Color accent;
  final bool animate;

  @override
  ConsumerState<_TetrisHomeWidget> createState() => _TetrisHomeWidgetState();
}

class _TetrisHomeWidgetState extends ConsumerState<_TetrisHomeWidget> {
  Timer? _timer;
  int _tick = 0;

  void _schedule() {
    _timer?.cancel();
    // Fast for the moving ones, once a minute for the calendars.
    // Only the visualiser moves fast (and only while playing, see build); the battery wave is slow.
    final period = !widget.animate
        ? const Duration(minutes: 1)
        : widget.kind == 'music'
            ? const Duration(milliseconds: 150)
            : widget.kind == 'battery'
                ? const Duration(milliseconds: 150)
                : const Duration(minutes: 1);
    _timer = widget.kind == 'music' || !widget.animate
        ? Timer.periodic(period, (_) {
            if (mounted) setState(() => _tick++);
          })
        : _burst(period, (_) {
            if (mounted) setState(() => _tick++);
          });
  }

  @override
  void initState() {
    super.initState();
    _schedule();
  }

  @override
  void didUpdateWidget(_TetrisHomeWidget old) {
    super.didUpdateWidget(old);
    if (old.kind != widget.kind || old.animate != widget.animate) _schedule();
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final now = DateTime.now();
    final t = _tick * 0.12;
    late final String label;
    late final List<List<int>> cells;
    switch (widget.kind) {
      case 'month':
        const months = ['JANUARY', 'FEBRUARY', 'MARCH', 'APRIL', 'MAY', 'JUNE', 'JULY', 'AUGUST', 'SEPTEMBER', 'OCTOBER', 'NOVEMBER', 'DECEMBER'];
        label = '${months[now.month - 1]} ${now.year}';
        final first = DateTime(now.year, now.month).weekday - 1; // Monday first
        final days = DateTime(now.year, now.month + 1, 0).day;
        final rows = ((first + days) / 7).ceil();
        cells = List.generate(rows, (r) => List.generate(7, (c) {
              final d = r * 7 + c - first + 1;
              if (d < 1 || d > days) return 0;
              if (d == now.day) return 4;
              return d < now.day ? 2 : 1;
            }));
      case 'day':
        final q = now.hour * 4 + now.minute ~/ 15;
        label = 'TODAY ${(q * 100 / 96).round()}%';
        cells = List.generate(4, (r) => List.generate(24, (h) {
              final i = h * 4 + r;
              return i < q ? 3 : i == q ? 4 : 1;
            }));
      case 'year':
        final day = now.difference(DateTime(now.year)).inDays; // 0-based
        final total = DateTime(now.year + 1).difference(DateTime(now.year)).inDays;
        label = '${now.year} ${(day * 100 / total).round()}%';
        cells = List.generate(7, (r) => List.generate(53, (w) {
              final i = w * 7 + r;
              return i >= total ? 0 : i < day ? 2 : i == day ? 4 : 1;
            }));
      case 'battery':
        final b = ref.watch(batteryProvider);
        final level = b.capacity ?? 0;
        label = 'BATTERY $level%${b.charging ? ' CHARGING' : ''}';
        final filled = (level / 4).round();
        final wave = b.charging && widget.animate ? (_tick % (filled + 6)) - 3 : -99;
        cells = List.generate(4, (r) => List.generate(25, (c) {
              if (c >= filled) return 1;
              if ((c - wave).abs() <= 1) return 4;
              return level <= 15 ? 4 : 3;
            }));
      default: // music
        final state = ref.watch(mediaPlaybackProvider).value;
        if (state == null || !state.available || state.title.isEmpty) return const SizedBox.shrink();
        label = state.title;
        const cols = 24, height = 6;
        cells = List.generate(height, (r) => List.generate(cols, (c) {
              final level = state.playing && widget.animate
                  ? (height * (0.35 + 0.3 * math.sin(t * 3.1 + c * 0.9) + 0.25 * math.sin(t * 5.3 + c * 2.3)).abs()).round()
                  : 1;
              final fromBottom = height - r;
              return fromBottom > level ? 1 : fromBottom == level ? 4 : 3;
            }));
    }
    // A dark card under the dots, so faint ones still read over a photo.
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 0, 24, 8),
      child: DecoratedBox(
        decoration: BoxDecoration(color: const Color(0x8C000000), borderRadius: BorderRadius.circular(22)),
        child: Padding(
        padding: const EdgeInsets.fromLTRB(14, 4, 14, 14),
        child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          TetrisDotLine(label, color: const Color(0xCCFFFFFF)),
          const SizedBox(height: 8),
          LayoutBuilder(
            builder: (context, box) {
              final cols = cells.first.length;
              final pitch = math.min(box.maxWidth * (cols <= 7 ? 0.6 : 0.9) / cols, cols <= 7 ? 34.0 : 22.0);
              return CustomPaint(
                size: Size(cols * pitch, cells.length * pitch),
                painter: _WidgetDots(cells, pitch, widget.accent),
              );
            },
          ),
        ],
      ),
      ),
      ),
    );
  }
}

class _WidgetDots extends CustomPainter {
  _WidgetDots(this.cells, this.pitch, this.accent);

  final List<List<int>> cells;
  final double pitch;
  final Color accent;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint();
    const colors = [Color(0x00000000), Color(0x33FFFFFF), Color(0x8CFFFFFF), Color(0xFFFFFFFF)];
    for (var r = 0; r < cells.length; r++) {
      for (var c = 0; c < cells[r].length; c++) {
        final v = cells[r][c];
        if (v == 0) continue;
        paint.color = v == 4 ? accent : colors[v];
        canvas.drawCircle(Offset((c + 0.5) * pitch, (r + 0.5) * pitch), pitch * (v >= 3 ? 0.36 : 0.3), paint);
      }
    }
  }

  @override
  bool shouldRepaint(_WidgetDots old) => true;
}

/// Apps with unread notifications, oldest first; empty while the dots are off.
List<String> _unread(WidgetRef ref) {
  if (!tetrisUnreadDots.watch(ref)) return const [];
  return ref.watch(desktopNotificationsProvider.select((s) {
    final apps = <String>[];
    for (final r in s.history.reversed) {
      final n = r.notification;
      final app = n.desktopEntry.isNotEmpty ? n.desktopEntry : n.appName;
      if (r.unread && !apps.contains(app)) apps.add(app);
    }
    return apps.join('\n');
  })).split('\n').where((a) => a.isNotEmpty).toList();
}

HomeWeatherInfo? _shown(HomeWeatherInfo w) => w.available && w.displayTemperature != null ? w : null;

String _sky(HomeWeatherInfo w) {
  return switch (w.condition.name) {
    'clear' => w.isDay ? 'SUNNY' : 'CLEAR',
    'partlyCloudy' => 'PARTLY CLOUDY',
    'cloudy' => 'CLOUDY',
    'fog' => 'FOG',
    'drizzle' => 'DRIZZLE',
    'rain' => 'RAIN',
    'snow' => 'SNOW',
    'storm' => 'STORM',
    _ => '',
  };
}

/// One line of dot text under the home clock, cut to the width it gets; letters the font lacks become spaces.
class TetrisDotLine extends StatelessWidget {
  const TetrisDotLine(this.text, {super.key, required this.color, this.lead});

  final String text;
  final Color color;

  /// A glyph before the text, in its own colour (the play mark).
  final (String, Color)? lead;

  static const double height = 13;

  static String fit(String text, int chars) {
    // Umlauts the German way: a dotted O this small reads as an 8.
    var t = text.toUpperCase().replaceAll('Ä', 'AE').replaceAll('Ö', 'OE').replaceAll('Ü', 'UE').replaceAll('ß', 'SS').split('').map((c) => _font.containsKey(c) ? c : ' ').join();
    t = t.replaceAll(RegExp(' +'), ' ').trim();
    return t.length <= chars ? t : '${t.substring(0, math.max(0, chars - 2)).trimRight()}..';
  }

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(top: 6),
      child: LayoutBuilder(
        builder: (context, box) {
          final chars = (box.maxWidth * 0.8 / (height / 7 * 6)).floor() - (lead == null ? 0 : 2);
          final line = fit(text, chars);
          return Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (lead != null) ...[
                TetrisDotText(lead!.$1, height: height, color: lead!.$2, stock: const SizedBox.shrink()),
                const SizedBox(width: height * 0.6),
              ],
              TetrisDotText(line, height: height, color: color, stock: Text(line, style: TextStyle(color: color))),
            ],
          );
        },
      ),
    );
  }
}

class _TetrisNowPlaying extends ConsumerWidget {
  const _TetrisNowPlaying({super.key, required this.accent});

  final Color accent;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final state = ref.watch(mediaPlaybackProvider).value;
    if (state == null || !state.available || state.title.isEmpty) return const SizedBox.shrink();
    final artist = state.artists.isEmpty ? '' : ' - ${state.artists.first}';
    final service = ref.read(mediaPlayerServiceProvider);
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: service.playPause,
      onLongPress: service.next,
      child: TetrisDotLine(
        '${state.title}$artist',
        color: const Color(0xCCFFFFFF),
        lead: (state.playing ? '>' : '=', accent),
      ),
    );
  }
}

/// [text] in the 5×7 dots, [height] tall; [stock] while dot text is off or for letters the font lacks.
class TetrisDotText extends ConsumerWidget {
  const TetrisDotText(this.text, {super.key, required this.height, required this.color, required this.stock});

  final String text;
  final double height;
  final Color color;
  final Widget stock;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final upper = text.toUpperCase();
    if (!tetrisDotText.watch(ref) || upper.split('').any((c) => !_font.containsKey(c))) return stock;
    final glyph = _text(upper);
    final pitch = height / 7;
    return CustomPaint(
      size: Size(glyph.first.length * pitch, height),
      painter: _DotPainter(glyph, pitch: pitch, lit: color),
    );
  }
}

/// Wi-Fi (levels 1-3), mobile signal (bars 1-4) and battery (filled in sevenths) in dots, or
/// Denial's own glyph while dot icons are off.
class TetrisStatusGlyph extends ConsumerWidget {
  const TetrisStatusGlyph.wifi({super.key, required this.level, required this.height, required this.color, required this.stock})
      : glyph = _wifi, fill = null;
  const TetrisStatusGlyph.signal({super.key, required this.level, required this.height, required this.color, required this.stock})
      : glyph = _signal, fill = null;
  TetrisStatusGlyph.battery({super.key, required double level, required this.height, required this.color, required Color this.fill, required this.stock})
      : glyph = _statusBattery((level.clamp(0.0, 1.0) * 7).round()), level = 0;

  final List<String> glyph;
  final int level;
  final double height;
  final Color color;
  final Color? fill;
  final Widget stock;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    if (!tetrisDotIcons.watch(ref)) return stock;
    final pitch = height / 7;
    return CustomPaint(
      size: Size(glyph.first.length * pitch, height),
      painter: _DotPainter(
        glyph,
        pitch: pitch,
        lit: color,
        dim: color.withValues(alpha: 0.25),
        level: level,
        accent: fill,
      ),
    );
  }
}

const _wifi = ['.33333.', '3.....3', '..222..', '.2...2.', '.......', '...1...', '.......'];
const _signal = ['......4', '......4', '....3.4', '....3.4', '..2.3.4', '..2.3.4', '1.2.3.4'];

List<String> _statusBattery(int fill) {
  final inner = 'a' * fill + '.' * (7 - fill);
  return ['#########.', '#$inner#.', '#$inner##', '#$inner##', '#$inner##', '#$inner#.', '#########.'];
}

/// Denial's lock glyph, or ours while the face is on.
class TetrisLockGlyph extends ConsumerWidget {
  const TetrisLockGlyph({super.key, required this.size, required this.stock});

  final double size;
  final Widget stock;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    if (!tetrisLockFace.watch(ref)) return stock;
    return CustomPaint(
      size: Size.square(size),
      painter: _DotPainter(_lockGlyph, pitch: size / 9, lit: _white),
    );
  }
}

/// The face, or null when Denial's own clock is wanted.
Widget? tetrisLockFaceFor(WidgetRef ref, HomeClockInfo clock, Set<HomeClockPart> parts, bool showStatus) {
  if (!tetrisLockFace.watch(ref)) return null;
  return TetrisLockFace(
    clock: clock,
    parts: parts,
    showStatus: showStatus,
    stacked: tetrisLockLayout.watch(ref) != 'line',
    style: tetrisLockLayout.watch(ref),
    centered: tetrisLockAlign.watch(ref) != 'left',
    accent: _accentOf(ref),
    grid: tetrisLockGrid.watch(ref),
    size: tetrisLockSize.watch(ref) / 100,
    weather: tetrisLockWeather.watch(ref) ? _shown(clock.weather) : null,
    animate: tetrisAnimations.watch(ref),  unread: _unread(ref),
  );
}

class TetrisLockFace extends StatelessWidget {
  const TetrisLockFace({
    super.key,
    required this.clock,
    required this.parts,
    required this.showStatus,
    required this.stacked,
    required this.centered,
    required this.accent,
    required this.grid,
    required this.size,
    this.widthShare = 0.62,
    this.middle = false,
    this.top = 0,
    this.weather,
    this.animate = true,
    this.unread = const [],
    this.style = 'line',
  });

  /// 'analog' or 'words' for those faces; anything else is digits ([stacked] or not).
  final String style;

  /// Apps with unread notifications: one accent dot each under the status.
  final List<String> unread;

  /// Shown as an animated dot icon and the temperature under the status; null hides the row.
  final HomeWeatherInfo? weather;

  /// Digits morph, charging waves and fills, the weather icon moves.
  final bool animate;

  /// Centred in the block's height too (the home tile), not hung from its top (the lock screen).
  final bool middle;

  /// Room above the face, as a share of the block's height (the home tile: under the status bar).
  final double top;

  /// The most of the block's width the time may take.
  final double widthShare;
  final HomeClockInfo clock;
  final Set<HomeClockPart> parts;
  final bool showStatus;
  final bool stacked;
  final bool centered;
  final Color accent;
  final bool grid;
  final double size;

  static const _weekdays = ['MON', 'TUE', 'WED', 'THU', 'FRI', 'SAT', 'SUN'];
  static const _months = ['JAN', 'FEB', 'MAR', 'APR', 'MAY', 'JUN', 'JUL', 'AUG', 'SEP', 'OCT', 'NOV', 'DEC'];

  @override
  Widget build(BuildContext context) {
    final now = clock.now;
    final minutes = now.minute.toString().padLeft(2, '0');
    final hours = isTwentyFourHourClock(context)
        ? now.hour.toString().padLeft(2, '0')
        : (now.hour % 12 == 0 ? 12 : now.hour % 12).toString().padLeft(2, '0');
    final time = switch (style) {
      'analog' => [_analog(now)],
      'words' => [_words(now)],
      _ => stacked ? [_text(hours), _text(minutes)] : [_text('$hours:$minutes')],
    };
    final date = _text('${_weekdays[now.weekday - 1]} ${now.day} ${_months[now.month - 1]}');

    final power = clock.power;
    final capacity = power.capacity;
    final charging = power.state == 'charging' || power.fastCharge;
    final low = !charging && capacity != null && capacity <= 15;
    final unlit = grid ? const Color(0x0DFFFFFF) : null; // faint: the digits must stay apart

    // Rows line up on their own (centre or left edge), so every layer (time, date, status) lines
    // up whatever it holds.
    final cross = centered ? CrossAxisAlignment.center : CrossAxisAlignment.start;
    return Align(
      alignment: middle
          ? (centered ? Alignment.center : Alignment.centerLeft)
          : (centered ? Alignment.topCenter : Alignment.topLeft),
      child: LayoutBuilder(
      builder: (context, box) {
        // The time takes the block's width, or its height less the details, whichever is tighter.
        final cols = time.map((line) => line.first.length).reduce(math.max);
        final rows = time.fold(0, (n, line) => n + line.length) + (time.length - 1);
        // The words need the room; a 65-dot-wide block at the digits' share would be too small to read.
        final share = style == 'words' ? math.max(widthShare, 0.86) : widthShare;
        final small = (box.maxWidth / 90).clamp(2.5, 4.0);
        final icon = small * 1.25;
        final details = small * 7 * 2 + small * 6 + (weather == null ? 0 : small * 7 + icon * 11);
        final room = box.maxHeight.isFinite ? box.maxHeight * (1 - top) : box.maxHeight;
        final pitch = math.min(box.maxWidth * share / cols, (room - details) / rows) * size;

        Widget dots(List<String> glyph, double p, Color lit, {Color? off}) => CustomPaint(
          size: Size(glyph.first.length * p, glyph.length * p),
          painter: _DotPainter(glyph, pitch: p, lit: lit, unlit: off),
        );
        Widget part(HomeClockPart kind, Widget child) => parts.contains(kind)
            ? child
            : Visibility(visible: false, maintainState: true, maintainAnimation: true, maintainSize: true, child: child);

        final status = Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            _ChargingBattery(capacity: capacity, charging: charging && animate, pitch: small, color: low ? accent : _white),
            SizedBox(width: small * 2),
            if (capacity != null) dots(_text('$capacity%'), small, _white),
            if (charging) ...[SizedBox(width: small * 2), dots(_bolt, small, accent)],
            if (unread.isNotEmpty) ...[
              SizedBox(width: small * 4),
              _UnreadDots(apps: unread, pitch: small * 1.4, accent: accent, animate: animate),
            ],
          ],
        );
        return Padding(
          padding: EdgeInsets.fromLTRB(small * 2, box.maxHeight.isFinite ? box.maxHeight * top : 0, small * 2, 0),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: cross,
            children: [
              part(
                HomeClockPart.time,
                Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: cross,
                  children: [
                    for (final (i, line) in time.indexed) ...[
                      if (i > 0) SizedBox(height: pitch),
                      Stack(
                        children: [
                          _MorphDots(
                            line,
                            pitch: pitch,
                            color: _white,
                            unlit: unlit,
                            accent: accent,
                            animate: animate,
                            charging: charging,
                            delay: i * 0.15,
                          ),
                          if (style == 'analog')
                            Positioned.fill(child: _SecondOrbit(pitch: pitch, accent: accent, animate: animate)),
                        ],
                      ),
                    ],
                  ],
                ),
              ),
              SizedBox(height: small * 4),
              part(
                HomeClockPart.date,
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    dots(const ['#'], small, accent),
                    SizedBox(width: small * 2),
                    dots(date, small, _white),
                  ],
                ),
              ),
              SizedBox(height: small * 2),
              if (showStatus) part(HomeClockPart.status, status) else SizedBox(height: small * 7),
              if (weather case final w?) ...[
                SizedBox(height: small * 7),
                Row(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.center,
                  children: [
                    _WeatherIcon(weather: w, pitch: icon, accent: accent, animate: animate),
                    SizedBox(width: icon * 2),
                    dots(_text('${w.displayTemperature}°'), icon * 11 / 7, _white),
                    SizedBox(width: icon * 2),
                    Column(
                      mainAxisSize: MainAxisSize.min,
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        dots(_text(_sky(w)), small * 0.8, const Color(0xE6FFFFFF)),
                        SizedBox(height: small * 1.6),
                        dots(_text(w.location.isEmpty ? '' : TetrisDotLine.fit(w.location.split(',').first, 12)), small * 0.8, accent),
                      ],
                    ),
                  ],
                ),
              ],
            ],
          ),
        );
      },
    ));
  }
}

/// The time's dots: on a new minute the dots that go out shrink and the new ones grow, in a sweep from the
/// left; when a charger is plugged in an accent wave runs across the lit dots. Still while [animate] is off.
class _MorphDots extends StatefulWidget {
  const _MorphDots(
    this.glyph, {
    required this.pitch,
    required this.color,
    required this.unlit,
    required this.accent,
    required this.animate,
    required this.charging,
    this.delay = 0,
  });

  final List<String> glyph;
  final double pitch;
  final Color color;
  final Color? unlit;
  final Color accent;
  final bool animate;
  final bool charging;

  /// Share of the morph the sweep waits before it starts (the second line of a stacked clock follows).
  final double delay;

  @override
  State<_MorphDots> createState() => _MorphDotsState();
}

class _MorphDotsState extends State<_MorphDots> with TickerProviderStateMixin {
  late final _morph = AnimationController(vsync: this, duration: const Duration(milliseconds: 900), value: 1);
  late final _wave = AnimationController(vsync: this, duration: const Duration(milliseconds: 1600), value: 1);
  late List<String> _from = widget.glyph;

  @override
  void initState() {
    super.initState();
    if (widget.animate) {
      // The face arrives: every dot grows in, in the same sweep as a new minute.
      _from = [for (final row in widget.glyph) '.' * row.length];
      _morph.forward(from: 0);
    }
  }

  @override
  void didUpdateWidget(_MorphDots old) {
    super.didUpdateWidget(old);
    final changed = !_DotPainter._same(old.glyph, widget.glyph);
    if (changed) {
      final fits = old.glyph.length == widget.glyph.length && old.glyph.first.length == widget.glyph.first.length;
      _from = fits && widget.animate ? old.glyph : widget.glyph;
      if (widget.animate && fits) _morph.forward(from: 0);
    }
    if (widget.charging && !old.charging && widget.animate) _wave.forward(from: 0);
  }

  @override
  void dispose() {
    _morph.dispose();
    _wave.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final g = widget.glyph;
    return CustomPaint(
      size: Size(g.first.length * widget.pitch, g.length * widget.pitch),
      painter: _MorphPainter(this, Listenable.merge([_morph, _wave])),
    );
  }
}

bool _lit(String c) => c == '#' || c == 'a' || c == 'm';

/// An analog clock 23 dots across: a faint disc of dots, the twelve hour marks (12 in the accent),
/// the hands as lines of dots and an accent centre. '#' white, 'a' accent, 'm' dim, 'u' faint.
List<String> _analog(DateTime now) {
  const n = 23, c = 11.0;
  final g = List.generate(n, (y) => List.generate(n, (x) => (x - c) * (x - c) + (y - c) * (y - c) <= 11.4 * 11.4 ? 'u' : '.'));
  void put(double x, double y, String v) {
    final xi = x.round(), yi = y.round();
    if (xi >= 0 && xi < n && yi >= 0 && yi < n) g[yi][xi] = v;
  }

  for (var h = 0; h < 12; h++) {
    final a = h * math.pi / 6 - math.pi / 2;
    put(c + 10.4 * math.cos(a), c + 10.4 * math.sin(a), h == 0 ? 'a' : 'm');
  }
  void hand(double turns, double length) {
    final a = turns * 2 * math.pi - math.pi / 2;
    for (var d = 0.0; d <= length; d += 0.3) {
      put(c + d * math.cos(a), c + d * math.sin(a), '#');
    }
  }

  hand(now.minute / 60, 8.6);
  hand(((now.hour % 12) + now.minute / 60) / 12, 5.6);
  put(c, c, 'a');
  return [for (final row in g) row.join()];
}

/// The second on the analog face: one accent dot running round inside the hour marks.
class _SecondOrbit extends StatefulWidget {
  const _SecondOrbit({required this.pitch, required this.accent, required this.animate});

  final double pitch;
  final Color accent;
  final bool animate;

  @override
  State<_SecondOrbit> createState() => _SecondOrbitState();
}

class _SecondOrbitState extends State<_SecondOrbit> {
  Timer? _timer;

  @override
  void initState() {
    super.initState();
    if (widget.animate) {
      // Four steps a second: it glides instead of ticking.
      _timer = Timer.periodic(const Duration(milliseconds: 250), (_) => setState(() {}));
    }
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (!widget.animate) return const SizedBox.shrink();
    final now = DateTime.now();
    final turns = (now.second + now.millisecond / 1000) / 60;
    return IgnorePointer(child: CustomPaint(painter: _OrbitPainter(turns, widget.pitch, widget.accent)));
  }
}

class _OrbitPainter extends CustomPainter {
  _OrbitPainter(this.turns, this.pitch, this.accent);

  final double turns;
  final double pitch;
  final Color accent;

  @override
  void paint(Canvas canvas, Size size) {
    final c = size.center(Offset.zero);
    final dot = Paint();
    // A short fading tail behind the second.
    for (var k = 0; k < 5; k++) {
      final a = (turns - k * 0.004) * 2 * math.pi - math.pi / 2;
      dot.color = accent.withValues(alpha: 1 - k * 0.2);
      canvas.drawCircle(c + Offset(math.cos(a), math.sin(a)) * pitch * 9.4, pitch * (0.3 - k * 0.04), dot);
    }
  }

  @override
  bool shouldRepaint(_OrbitPainter old) => old.turns != turns || old.pitch != pitch;
}

const _wordRows = [
  'ITLISASAMPM',
  'ACQUARTERDC',
  'TWENTYFIVEX',
  'HALFSTENFTO',
  'PASTERUNINE',
  'ONESIXTHREE',
  'FOURFIVETWO',
  'EIGHTELEVEN',
  'SEVENTWELVE',
  'TENSEOCLOCK',
];

/// (row, first letter, length) of each word the word clock lights.
const _wordAt = {
  'IT': (0, 0, 2), 'IS': (0, 3, 2), 'A': (1, 0, 1), 'QUARTER': (1, 2, 7), 'TWENTY': (2, 0, 6),
  'FIVE_M': (2, 6, 4), 'HALF': (3, 0, 4), 'TEN_M': (3, 5, 3), 'TO': (3, 9, 2), 'PAST': (4, 0, 4),
  'NINE': (4, 7, 4), 'ONE': (5, 0, 3), 'SIX': (5, 3, 3), 'THREE': (5, 6, 5), 'FOUR': (6, 0, 4),
  'FIVE': (6, 4, 4), 'TWO': (6, 8, 3), 'EIGHT': (7, 0, 5), 'ELEVEN': (7, 5, 6), 'SEVEN': (8, 0, 5),
  'TWELVE': (8, 5, 6), 'TEN': (9, 0, 3), 'OCLOCK': (9, 5, 6),
};

const _hourWords = ['TWELVE', 'ONE', 'TWO', 'THREE', 'FOUR', 'FIVE', 'SIX', 'SEVEN', 'EIGHT', 'NINE', 'TEN', 'ELEVEN'];

/// The words lit for [now], to the five minutes below it.
List<String> _wordsFor(DateTime now) {
  final m5 = now.minute ~/ 5;
  final hour = _hourWords[(now.hour + (m5 >= 7 ? 1 : 0)) % 12];
  return [
    'IT', 'IS',
    ...switch (m5) {
      0 => ['OCLOCK'],
      1 => ['FIVE_M', 'PAST'],
      2 => ['TEN_M', 'PAST'],
      3 => ['A', 'QUARTER', 'PAST'],
      4 => ['TWENTY', 'PAST'],
      5 => ['TWENTY', 'FIVE_M', 'PAST'],
      6 => ['HALF', 'PAST'],
      7 => ['TWENTY', 'FIVE_M', 'TO'],
      8 => ['TWENTY', 'TO'],
      9 => ['A', 'QUARTER', 'TO'],
      10 => ['TEN_M', 'TO'],
      _ => ['FIVE_M', 'TO'],
    },
    hour,
  ];
}

/// The word clock: an 11×10 letter grid in the dot font, the time's words lit and the rest faint, and
/// under it one accent dot for each minute past the five.
List<String> _words(DateTime now) {
  final on = List.generate(10, (_) => List.filled(11, false));
  for (final w in _wordsFor(now)) {
    final (row, x, len) = _wordAt[w]!;
    for (var i = 0; i < len; i++) {
      on[row][x + i] = true;
    }
  }
  final out = <String>[];
  for (var row = 0; row < 10; row++) {
    if (row > 0) out.add('.' * 65);
    final lines = List.filled(7, '');
    for (var col = 0; col < 11; col++) {
      final g = _font[_wordRows[row][col]]!;
      for (var y = 0; y < 7; y++) {
        // Every letter 5 dots wide (I and the like are narrower), so the columns line up.
        final cell = g[y].padLeft((5 + g[y].length) ~/ 2, '.').padRight(5, '.');
        lines[y] += (col == 0 ? '' : '.') + cell.replaceAll('#', on[row][col] ? '#' : 'u');
      }
    }
    out.addAll(lines);
  }
  final extra = now.minute % 5;
  final marks = List.generate(4, (i) => i < extra ? 'a' : 'u').join('.....');
  final pad = (65 - marks.length) ~/ 2;
  out
    ..add('.' * 65)
    ..add('.' * 65)
    ..add(('.' * pad + marks).padRight(65, '.'));
  return out;
}

class _MorphPainter extends CustomPainter {
  _MorphPainter(this.s, Listenable repaint) : super(repaint: repaint);

  final _MorphDotsState s;

  @override
  void paint(Canvas canvas, Size size) {
    final w = s.widget;
    final to = w.glyph, from = s._from;
    final pitch = w.pitch, r = pitch * 0.32;
    final cols = to.first.length;
    final t = s._morph.value, wave = s._wave.value;
    final halo = Paint()
      ..color = const Color(0xA0000000)
      ..maskFilter = MaskFilter.blur(BlurStyle.normal, pitch * 0.45);
    final off = w.unlit == null ? null : (Paint()..color = w.unlit!);
    final dot = Paint();
    final faint = Paint()..color = const Color(0x12FFFFFF);
    for (final shade in [true, false]) {
      for (var y = 0; y < to.length; y++) {
        for (var x = 0; x < cols; x++) {
          final ca = from[y][x], cb = to[y][x];
          final a = _lit(ca), b = _lit(cb);
          final at = Offset((x + 0.5) * pitch, (y + 0.5) * pitch);
          // Each column starts a little after the one on its left.
          final local = ((t - w.delay - x / cols * 0.45) / 0.4).clamp(0.0, 1.0);
          final k = a && b ? 1.0 : a ? 1 - Curves.easeIn.transform(local) : b ? Curves.easeOutBack.transform(local) : 0.0;
          if (k <= 0.01) {
            if (!shade && cb == 'u') {
              canvas.drawCircle(at, r, faint);
            } else if (!shade && off != null) {
              canvas.drawCircle(at, r, off);
            }
            continue;
          }
          if (shade) {
            canvas.drawCircle(at, r * 1.7 * k.clamp(0, 1), halo);
            continue;
          }
          // The charging wave: a bright band moving left to right, a few columns wide.
          final band = wave >= 1 ? 0.0 : (1 - ((x / cols) - (wave * 1.5 - 0.25)).abs() * 5).clamp(0.0, 1.0);
          // A dot just appearing flashes in the accent before it settles.
          final fresh = !a && b && local < 1 ? (1 - local) * 0.8 : 0.0;
          final base = switch (b ? cb : ca) { 'a' => w.accent, 'm' => w.color.withValues(alpha: 0.55), _ => w.color };
          dot.color = Color.lerp(base, w.accent, math.max(band, fresh))!;
          canvas.drawCircle(at, r * k * (1 + band * 0.25), dot);
        }
      }
    }
  }

  @override
  bool shouldRepaint(_MorphPainter old) => true;
}

/// One accent dot per app with unread notifications. A new one springs in and sends out a ripple; they
/// all breathe slowly so the face says "something waits" without a number.
class _UnreadDots extends StatefulWidget {
  const _UnreadDots({required this.apps, required this.pitch, required this.accent, required this.animate});

  final List<String> apps;
  final double pitch;
  final Color accent;
  final bool animate;

  static const max = 6;

  @override
  State<_UnreadDots> createState() => _UnreadDotsState();
}

class _UnreadDotsState extends State<_UnreadDots> with SingleTickerProviderStateMixin {
  late final _arrive = AnimationController(vsync: this, duration: const Duration(milliseconds: 1100));
  Timer? _breath;
  int _tick = 0;

  @override
  void initState() {
    super.initState();
    if (widget.animate) _arrive.forward(from: 0);
    _sync();
  }

  void _sync() {
    if (widget.animate && _breath == null) {
      _breath = _burst(const Duration(milliseconds: 100), (_) => setState(() => _tick++));
    } else if (!widget.animate) {
      _breath?.cancel();
      _breath = null;
    }
  }

  @override
  void didUpdateWidget(_UnreadDots old) {
    super.didUpdateWidget(old);
    _sync();
    if (widget.animate && widget.apps.any((a) => !old.apps.contains(a))) _arrive.forward(from: 0);
  }

  @override
  void dispose() {
    _breath?.cancel();
    _arrive.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final n = math.min(widget.apps.length, _UnreadDots.max);
    return AnimatedBuilder(
      animation: _arrive,
      builder: (context, _) => CustomPaint(
        size: Size(n * widget.pitch * 1.6, widget.pitch * 1.6),
        painter: _UnreadPainter(
          n,
          widget.pitch,
          widget.accent,
          widget.animate ? _arrive.value : 1,
          widget.animate ? 0.5 + 0.5 * math.sin(_tick / 30 * 2 * math.pi) : 1,
        ),
      ),
    );
  }
}

class _UnreadPainter extends CustomPainter {
  _UnreadPainter(this.n, this.pitch, this.accent, this.arrive, this.breath);

  final int n;
  final double pitch;
  final Color accent;
  final double arrive;
  final double breath;

  @override
  void paint(Canvas canvas, Size size) {
    final step = pitch * 1.6, r = pitch * 0.38;
    final dot = Paint();
    for (var i = 0; i < n; i++) {
      final at = Offset((i + 0.5) * step, size.height / 2);
      final newest = i == n - 1;
      final grow = newest ? Curves.elasticOut.transform((arrive * 1.6).clamp(0.0, 1.0)) : 1.0;
      dot.color = accent.withValues(alpha: 0.65 + 0.35 * breath);
      canvas.drawCircle(at, r * grow, dot);
      if (newest && arrive < 1) {
        // Two rings, one after the other, out from the new dot.
        for (final lag in [0.0, 0.25]) {
          final t = ((arrive - lag) / 0.75).clamp(0.0, 1.0);
          if (t <= 0 || t >= 1) continue;
          canvas.drawCircle(
            at,
            r + pitch * 3 * Curves.easeOut.transform(t),
            Paint()
              ..style = PaintingStyle.stroke
              ..strokeWidth = pitch * 0.25 * (1 - t)
              ..color = accent.withValues(alpha: 0.8 * (1 - t)),
          );
        }
      }
    }
  }

  @override
  bool shouldRepaint(_UnreadPainter old) => true;
}

/// The heads-up pop-up's entrance: on top of Denial's slide it fades in and springs from a little smaller.
class TetrisBannerTransition extends ConsumerWidget {
  const TetrisBannerTransition({super.key, required this.animation, required this.child});

  final Animation<double> animation;
  final Widget child;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    if (!tetrisNotifyFx.watch(ref)) return child;
    final spring = CurvedAnimation(parent: animation, curve: Curves.easeOutBack, reverseCurve: Curves.easeIn);
    return FadeTransition(
      opacity: CurvedAnimation(parent: animation, curve: const Interval(0, 0.6)),
      child: ScaleTransition(
        scale: Tween<double>(begin: 0.88, end: 1).animate(spring),
        alignment: Alignment.topCenter,
        child: child,
      ),
    );
  }
}

/// A pop-up card with a row of accent dots along its bottom edge: they light from the middle out as it
/// arrives, then go out from both ends over the five seconds it stays.
class TetrisBannerFx extends ConsumerStatefulWidget {
  const TetrisBannerFx({super.key, required this.timed, required this.child});

  /// The pop-up goes by itself after five seconds (a ringing call does not).
  final bool timed;
  final Widget child;

  @override
  ConsumerState<TetrisBannerFx> createState() => _TetrisBannerFxState();
}

class _TetrisBannerFxState extends ConsumerState<TetrisBannerFx> with SingleTickerProviderStateMixin {
  // 0.4 s lighting up, 5 s running out; Denial hides the pop-up after 5 s from its own timer.
  late final _t = AnimationController(vsync: this, duration: const Duration(milliseconds: 5400))..forward();

  @override
  void dispose() {
    _t.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (!tetrisNotifyFx.watch(ref)) return widget.child;
    final accent = _accentOf(ref);
    return Stack(
      children: [
        widget.child,
        Positioned(
          left: 28,
          right: 28,
          bottom: 7,
          height: 5,
          child: IgnorePointer(
            child: RepaintBoundary(
              child: CustomPaint(painter: _BannerDotsPainter(_t, accent, widget.timed)),
            ),
          ),
        ),
      ],
    );
  }
}

class _BannerDotsPainter extends CustomPainter {
  _BannerDotsPainter(this.t, this.accent, this.timed) : super(repaint: t);

  final Animation<double> t;
  final Color accent;
  final bool timed;

  @override
  void paint(Canvas canvas, Size size) {
    const pitch = 9.0;
    final n = (size.width / pitch).floor();
    final ms = t.value * 5400;
    final light = Curves.easeOut.transform((ms / 400).clamp(0.0, 1.0));
    final left = timed ? 1 - ((ms - 400) / 5000).clamp(0.0, 1.0) : 1.0;
    final dot = Paint();
    final x0 = (size.width - (n - 1) * pitch) / 2;
    for (var i = 0; i < n; i++) {
      // Distance from the middle, 0..1.
      final d = ((i - (n - 1) / 2).abs() / ((n - 1) / 2)).clamp(0.0, 1.0);
      if (d > light || d > left) {
        dot.color = const Color(0x1FFFFFFF);
      } else {
        // The ends that are about to go out glow brightest.
        final edge = (1 - (left - d) * 6).clamp(0.0, 1.0);
        dot.color = Color.lerp(accent.withValues(alpha: 0.75), const Color(0xFFFFFFFF), edge * 0.6)!;
      }
      canvas.drawCircle(Offset(x0 + i * pitch, size.height / 2), 2.0, dot);
    }
  }

  @override
  bool shouldRepaint(_BannerDotsPainter old) => old.accent != accent || old.timed != timed;
}

/// Over the unlock slide: a row of accent dots on the edge between the lock screen going up and home
/// coming up, brightest halfway, with sparks trailing below it. [slide] runs 0 (locked) to 1 (home).
class TetrisUnlockSeam extends ConsumerWidget {
  const TetrisUnlockSeam({super.key, required this.slide});

  final double slide;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    if (slide <= 0 || slide >= 1 || !tetrisUnlockFx.watch(ref)) return const SizedBox.shrink();
    final accent = _accentOf(ref);
    return IgnorePointer(
      child: RepaintBoundary(child: CustomPaint(size: Size.infinite, painter: _SeamPainter(slide, accent))),
    );
  }
}

class _SeamPainter extends CustomPainter {
  _SeamPainter(this.slide, this.accent);

  final double slide;
  final Color accent;

  @override
  void paint(Canvas canvas, Size size) {
    const pitch = 18.0;
    final y = size.height * (1 - slide);
    final strength = math.sin(math.pi * slide);
    final n = (size.width / pitch).ceil();
    final glow = Paint()
      ..color = accent.withValues(alpha: 0.45 * strength)
      ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 14);
    canvas.drawRect(Rect.fromLTRB(0, y - 6, size.width, y + 6), glow);
    final dot = Paint();
    for (var i = 0; i < n; i++) {
      final x = (i + 0.5) * pitch;
      // A wave along the seam so it shimmers instead of reading as a line.
      final w = 0.6 + 0.4 * math.sin(i * 0.7 + slide * 18);
      dot.color = Color.lerp(accent, const Color(0xFFFFFFFF), 0.35 * w)!.withValues(alpha: strength * w);
      canvas.drawCircle(Offset(x, y), 3.2, dot);
      // Sparks: a few columns leave dots behind under the seam, fading with distance.
      final h = (i * 7919) % 13;
      if (h < 5) {
        for (var k = 1; k <= 3; k++) {
          final sy = y + k * pitch * (0.8 + h * 0.15);
          if (sy > size.height) break;
          dot.color = accent.withValues(alpha: strength * 0.55 / k);
          canvas.drawCircle(Offset(x, sy), 2.6 - k * 0.5, dot);
        }
      }
    }
  }

  @override
  bool shouldRepaint(_SeamPainter old) => old.slide != slide || old.accent != accent;
}

/// A home icon that squeezes under the finger and springs back when let go.
class TetrisTilePress extends ConsumerStatefulWidget {
  const TetrisTilePress({super.key, required this.child});

  final Widget child;

  @override
  ConsumerState<TetrisTilePress> createState() => _TetrisTilePressState();
}

class _TetrisTilePressState extends ConsumerState<TetrisTilePress> {
  bool _down = false;

  void _set(bool down) {
    if (_down != down) setState(() => _down = down);
  }

  @override
  Widget build(BuildContext context) {
    if (!tetrisLaunchFx.watch(ref)) return widget.child;
    return Listener(
      onPointerDown: (_) => _set(true),
      onPointerUp: (_) => _set(false),
      onPointerCancel: (_) => _set(false),
      child: AnimatedScale(
        scale: _down ? 0.88 : 1,
        duration: Duration(milliseconds: _down ? 110 : 520),
        curve: _down ? Curves.easeOutCubic : Curves.elasticOut,
        child: widget.child,
      ),
    );
  }
}

/// Over an app's card as it flies out of its home icon: a ring of accent dots bursts from [at], the icon.
class TetrisLaunchBurst extends ConsumerStatefulWidget {
  const TetrisLaunchBurst({super.key, required this.at});

  final Rect at;

  @override
  ConsumerState<TetrisLaunchBurst> createState() => _TetrisLaunchBurstState();
}

class _TetrisLaunchBurstState extends ConsumerState<TetrisLaunchBurst> with SingleTickerProviderStateMixin {
  late final _t = AnimationController(vsync: this, duration: const Duration(milliseconds: 650))..forward();

  @override
  void dispose() {
    _t.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (!tetrisLaunchFx.watch(ref)) return const SizedBox.shrink();
    final accent = _accentOf(ref);
    return Positioned.fromRect(
      rect: Rect.fromCenter(center: widget.at.center, width: 300, height: 300),
      child: IgnorePointer(child: CustomPaint(painter: _BurstPainter(_t, accent))),
    );
  }
}

class _BurstPainter extends CustomPainter {
  _BurstPainter(this.t, this.accent) : super(repaint: t);

  final Animation<double> t;
  final Color accent;

  @override
  void paint(Canvas canvas, Size size) {
    final v = t.value;
    if (v >= 1) return;
    final c = size.center(Offset.zero);
    final out = Curves.easeOutCubic.transform(v);
    final dot = Paint();
    // Two rings: an inner fast one in white, an outer slower one in the accent.
    for (final (ring, count, reach, color, r) in [
      (0, 12, 120.0, accent, 4.5),
      (1, 8, 80.0, const Color(0xFFFFFFFF), 3.2),
    ]) {
      for (var i = 0; i < count; i++) {
        final a = 2 * math.pi * i / count + ring * math.pi / count + v * 0.6;
        final d = 34 + reach * out;
        dot.color = color.withValues(alpha: (1 - v) * (1 - v));
        canvas.drawCircle(c + Offset(math.cos(a), math.sin(a)) * d, r * (1 - v * 0.6), dot);
      }
    }
  }

  @override
  bool shouldRepaint(_BurstPainter old) => old.accent != accent;
}

/// A quick settings tile: squeezes a little under the finger and springs back; turning on sends dots
/// out of [tapAt] (a share of the tile's width, 0.5 when not tapped).
class TetrisTileFx extends ConsumerStatefulWidget {
  const TetrisTileFx({super.key, required this.active, required this.tapAt, required this.child});

  final bool active;
  final double Function() tapAt;
  final Widget child;

  @override
  ConsumerState<TetrisTileFx> createState() => _TetrisTileFxState();
}

class _TetrisTileFxState extends ConsumerState<TetrisTileFx> with SingleTickerProviderStateMixin {
  late final _spark = AnimationController(vsync: this, duration: const Duration(milliseconds: 700), value: 1);
  bool _down = false;
  bool _on = true;
  double _at = 0.5;

  @override
  void didUpdateWidget(TetrisTileFx old) {
    super.didUpdateWidget(old);
    if (widget.active && !old.active && _on) {
      _at = widget.tapAt();
      _spark.forward(from: 0);
    }
  }

  @override
  void dispose() {
    _spark.dispose();
    super.dispose();
  }

  void _set(bool down) {
    if (_down != down) setState(() => _down = down);
  }

  @override
  Widget build(BuildContext context) {
    _on = tetrisTileFx.watch(ref);
    if (!_on) return widget.child;
    final accent = _accentOf(ref);
    return Listener(
      onPointerDown: (_) => _set(true),
      onPointerUp: (_) => _set(false),
      onPointerCancel: (_) => _set(false),
      child: AnimatedScale(
        scale: _down ? 0.94 : 1,
        duration: Duration(milliseconds: _down ? 100 : 480),
        curve: _down ? Curves.easeOutCubic : Curves.elasticOut,
        child: Stack(
          clipBehavior: Clip.none,
          children: [
            widget.child,
            Positioned.fill(
              child: IgnorePointer(
                child: CustomPaint(painter: _SparkPainter(_spark, accent, () => _at)),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _SparkPainter extends CustomPainter {
  _SparkPainter(this.t, this.accent, this.at) : super(repaint: t);

  final Animation<double> t;
  final Color accent;
  final double Function() at;

  @override
  void paint(Canvas canvas, Size size) {
    final v = t.value;
    if (v >= 1) return;
    final c = Offset(size.width * at(), size.height / 2);
    final out = Curves.easeOutCubic.transform(v);
    final dot = Paint();
    const n = 14;
    for (var i = 0; i < n; i++) {
      // Uneven angles and reaches, fixed per dot, so it reads as sparks rather than a ring.
      final a = 2 * math.pi * i / n + (i * 37 % 11) / 11 * 0.5;
      final reach = size.height * (0.55 + (i * 53 % 7) / 7 * 0.6);
      final p = c + Offset(math.cos(a), math.sin(a)) * reach * out;
      dot.color = (i.isEven ? accent : const Color(0xFFFFFFFF)).withValues(alpha: (1 - v) * (1 - v));
      canvas.drawCircle(p, 3.2 * (1 - v * 0.5), dot);
    }
  }

  @override
  bool shouldRepaint(_SparkPainter old) => old.accent != accent;
}

/// The lock photo and its subject mask, decoded once and shared by home's backdrop and the subject over the
/// clock. The photo is the lock screen's wallpaper setting, shown at once; the mask comes from wallpaper-depth's
/// cache, used only when `lock-mask.json` names that photo (a new photo's mask takes minutes on the CPU).
class _HomePhoto {
  static ui.Image? photo;
  static ui.Image? mask;
  static int _loaded = -1;
  static final listeners = <VoidCallback>{};

  /// The photo's strongest colour, made bright enough to draw dots in; null without a photo.
  static Color? tint;

  /// Shrinks the photo to 24×24 and takes the most common hue among its colourful pixels.
  static Future<Color?> _tintOf(ui.Image image) async {
    const n = 24;
    final rec = ui.PictureRecorder();
    Canvas(rec).drawImageRect(image, Offset.zero & Size(image.width.toDouble(), image.height.toDouble()),
        Rect.fromLTWH(0, 0, n.toDouble(), n.toDouble()), Paint()..filterQuality = FilterQuality.medium);
    final small = await rec.endRecording().toImage(n, n);
    final data = await small.toByteData(format: ui.ImageByteFormat.rawRgba);
    small.dispose();
    if (data == null) return null;
    // 12 hue buckets, each pixel weighted by how colourful it is.
    final weight = List.filled(12, 0.0);
    final sums = List.generate(12, (_) => [0.0, 0.0, 0.0]);
    for (var i = 0; i < n * n; i++) {
      final c = Color.fromARGB(255, data.getUint8(i * 4), data.getUint8(i * 4 + 1), data.getUint8(i * 4 + 2));
      final hsv = HSVColor.fromColor(c);
      final w = hsv.saturation * hsv.value;
      if (w < 0.15) continue;
      final b = (hsv.hue / 30).floor() % 12;
      weight[b] += w;
      sums[b][0] += hsv.hue * w;
      sums[b][1] += hsv.saturation * w;
    }
    var best = -1;
    for (var b = 0; b < 12; b++) {
      if (weight[b] > 0 && (best < 0 || weight[b] > weight[best])) best = b;
    }
    if (best < 0) return null; // a grey photo: keep the orange
    final hue = sums[best][0] / weight[best];
    final sat = (sums[best][1] / weight[best]).clamp(0.55, 0.9);
    return HSVColor.fromAHSV(1, hue, sat, 1).toColor();
  }

  static Future<void>? _pending;
  static String? _wall;

  /// Loads once per mask generation and lock photo; every caller waits for the same load.
  static Future<void> load(int generation, String wallpaper) {
    if (_loaded == generation && _wall == wallpaper && _pending != null) return _pending!;
    _loaded = generation;
    _wall = wallpaper;
    return _pending = _load(wallpaper);
  }

  static String _file(String resource) => resource.startsWith('file:') ? Uri.parse(resource).toFilePath() : resource;

  static Future<void> _load(String wallpaper) async {
    Future<ui.Image> decode(String path, {int? width}) async {
      final codec = await ui.instantiateImageCodec(await File(path).readAsBytes(), targetWidth: width);
      final image = (await codec.getNextFrame()).image;
      codec.dispose();
      return image;
    }

    ui.Image? p, m;
    final env = Platform.environment;
    final dir = '${env['XDG_CACHE_HOME'] ?? '${env['HOME']}/.cache'}/denial/wallpaper-depth';
    String? masked;
    try {
      final side = jsonDecode(await File('$dir/lock-mask.json').readAsString());
      masked = side is Map ? side['wallpaper'] as String? : null;
    } on Object {
      masked = null;
    }
    // No lock wallpaper set: the photo the last mask was made for, as before.
    final wall = wallpaper.isNotEmpty ? wallpaper : masked;
    try {
      if (wall != null) p = await decode(_file(wall), width: 1440);
    } on Object {
      p = null;
    }
    try {
      if (p != null && masked != null && _file(masked) == _file(wall!)) m = await decode('$dir/lock-mask.png');
    } on Object {
      m = null;
    }
    photo = p;
    mask = m;
    tint = p == null ? null : await _tintOf(p);
    for (final l in List.of(listeners)) {
      l();
    }
  }

  /// Where [image] lands when it covers [screen], centred (as the lock screen draws it).
  static (Rect, Rect) cover(ui.Image image, Size screen) {
    final w = image.width.toDouble(), h = image.height.toDouble();
    final scale = math.max(screen.width / w, screen.height / h);
    final dst = Rect.fromCenter(center: screen.center(Offset.zero), width: w * scale, height: h * scale);
    return (Offset.zero & Size(w, h), dst);
  }
}

/// Home's icons in the wallpaper's colour (Icons (CMF) → Icon colour). Our icons are white and orange dots on a
/// black tile; each channel becomes R·a + B·(1−a), which keeps white white and black black and turns the
/// orange (R high, B low) into the colour a. The tile is lifted a little towards a dark shade of it.
class TetrisIconTint extends ConsumerStatefulWidget {
  const TetrisIconTint({super.key, required this.child});

  final Widget child;

  @override
  ConsumerState<TetrisIconTint> createState() => _TetrisIconTintState();
}

class _TetrisIconTintState extends ConsumerState<TetrisIconTint> {
  // The last colour any icon took: new icons (the drawer's, each time it opens) start from it, and keep it
  // while the photo's colour loads, instead of flashing orange and fading over.
  static Color? _last;

  void _changed() {
    if (mounted) setState(() {});
  }

  @override
  void initState() {
    super.initState();
    _HomePhoto.listeners.add(_changed);
  }

  @override
  void dispose() {
    _HomePhoto.listeners.remove(_changed);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final build = context.dependOnInheritedWidgetOfExactType<_DotBuildScope>()?.state;
    final icon = build == null
        ? widget.child
        : AnimatedBuilder(animation: build._t, child: widget.child, builder: (_, child) => build.masked(child!));
    var to = tetrisIconTint.watch(ref) == 'orange' ? null : _themeAccent(ref);
    final loading = tetrisAccentMode.watch(ref) == 'wallpaper' && ref.watch(_photoTintProvider).value == null;
    if (to != null && loading && _last != null) to = _last;
    final from = _last ?? to;
    _last = to;
    // The icons are drawn orange: nothing to do for orange.
    if (to == null || to == _accents['orange']) return icon;
    // A new photo fades the icons over to its colour.
    return TweenAnimationBuilder<Color?>(
      tween: ColorTween(begin: from, end: to),
      duration: const Duration(milliseconds: 900),
      curve: Curves.easeInOut,
      child: icon,
      builder: (context, c, child) {
        final a = c ?? to!;
        List<double> row(double ac, double lift) {
          final k = 1 - lift;
          return [ac * k, 0.0, (1 - ac) * k, 0.0, lift * 255];
        }

        final filter = ColorFilter.matrix([
          ...row(a.r, a.r * 0.14),
          ...row(a.g, a.g * 0.14),
          ...row(a.b, a.b * 0.14),
          0.0, 0.0, 0.0, 1.0, 0.0,
        ]);
        // Next to the drawer's dot mask a colour filter layer was dropped (the icons stayed orange while
        // building); as an image filter it holds.
        if (build != null) return ImageFiltered(imageFilter: filter, child: child);
        return ColorFiltered(colorFilter: filter, child: child);
      },
    );
  }
}

/// Light along the screen's edge, over everything: two breaths for a new notification, a run up both
/// sides when charging starts (Style (CMF) → Edge light …). The phone has no Glyph lights; this stands in.
class TetrisEdgeLights extends ConsumerStatefulWidget {
  const TetrisEdgeLights({super.key});

  @override
  ConsumerState<TetrisEdgeLights> createState() => _TetrisEdgeLightsState();
}

class _TetrisEdgeLightsState extends ConsumerState<TetrisEdgeLights> with TickerProviderStateMixin {
  late final _pulse = AnimationController(vsync: this, duration: const Duration(milliseconds: 1800));
  late final _run = AnimationController(vsync: this, duration: const Duration(milliseconds: 1500));
  int? _seen;

  @override
  void dispose() {
    _pulse.dispose();
    _run.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    ref.listen(desktopNotificationsProvider, (_, state) {
      var newest = 0;
      var unread = false;
      for (final r in state.history) {
        if (r.sequence > newest) {
          newest = r.sequence;
          unread = r.unread;
        }
      }
      final first = _seen == null;
      final fresh = !first && newest > _seen!;
      _seen = newest;
      if (!fresh || !unread || state.doNotDisturb) return;
      final settings = ref.read(shellSettingsProvider);
      if (tetrisEdgeNotify.read(settings)) _pulse.forward(from: 0);
      _alert(ref, 'notify', tetrisNotifySound.read(settings));
    });
    ref.listen(batteryProvider.select((b) => b.charging), (was, now) {
      if (was != false || !now) return;
      final settings = ref.read(shellSettingsProvider);
      if (tetrisEdgeCharge.read(settings)) _run.forward(from: 0);
      if (!ref.read(desktopNotificationsProvider).doNotDisturb) _alert(ref, 'charge', tetrisChargeSound.read(settings));
    });
    ref.listen(
        referenceShellProvider.select((s) => s.systemOverlay?.appId == 'dev.denial.tetris-assistant'), (was, now) {
      if (now && was != true && tetrisEdgeAssistant.read(ref.read(shellSettingsProvider))) _run.forward(from: 0);
    });
    final accent = _themeAccent(ref);
    return IgnorePointer(
      child: RepaintBoundary(
        child: CustomPaint(
          size: Size.infinite,
          painter: _EdgePainter(_pulse, _run, accent),
        ),
      ),
    );
  }
}

/// A sound in Sound mode (at the Notifications volume), two buzzes in Vibrate, nothing in Silent.
void _alert(WidgetRef ref, String kind, String choice) {
  final settings = ref.read(shellSettingsProvider);
  switch (tetrisSoundMode.read(settings)) {
    case 'ring':
      _play(kind, choice, tetrisVolNotify.read(settings) / 100);
    case 'vibrate':
      final haptics = ref.read(hapticsServiceProvider);
      haptics.play(HapticKind.heavyClick);
      Timer(const Duration(milliseconds: 220), () => haptics.play(HapticKind.heavyClick));
  }
}

/// Plays one of our sounds (tools/install-rice.sh puts them in ~/.local/share/tetris-rice/sounds) through PipeWire.
/// shortcut: [volume] is on top of the main volume (one PipeWire sink); a separate sink would make it independent.
void _play(String kind, String choice, [double volume = 1]) {
  if (choice == 'off' || volume <= 0) return;
  final home = Platform.environment['HOME'];
  final file = '$home/.local/share/tetris-rice/sounds/$kind-$choice.wav';
  if (home == null || !File(file).existsSync()) return;
  Process.start('pw-play', ['--media-role', 'Notification', '--volume', volume.toStringAsFixed(2), file],
      mode: ProcessStartMode.detached).ignore();
}

class _EdgePainter extends CustomPainter {
  _EdgePainter(this.pulse, this.run, this.accent) : super(repaint: Listenable.merge([pulse, run]));

  final Animation<double> pulse;
  final Animation<double> run;
  final Color accent;

  @override
  void paint(Canvas canvas, Size size) {
    final p = pulse.value, q = run.value;
    final breathing = p > 0 && p < 1;
    final running = q > 0 && q < 1;
    if (!breathing && !running) return;
    final radius = size.width * 0.11;
    final edge = RRect.fromRectAndRadius((Offset.zero & size).deflate(1.5), Radius.circular(radius));
    final path = Path()..addRRect(edge);
    void stroke(Path path, double strength) {
      if (strength <= 0) return;
      canvas.drawPath(
        path,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 14
          ..color = accent.withValues(alpha: 0.55 * strength)
          ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 12),
      );
      canvas.drawPath(
        path,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 3
          ..color = Color.lerp(accent, const Color(0xFFFFFFFF), 0.3)!.withValues(alpha: strength),
      );
    }

    if (breathing) {
      // Two breaths: up, down, up, down.
      stroke(path, math.pow(math.sin(p * 2 * math.pi).abs(), 1.5).toDouble());
    }
    if (running) {
      // From the bottom middle up both sides, meeting at the top; then the whole edge fades.
      final metric = path.computeMetrics().first;
      final total = metric.length;
      final grow = Curves.easeInOutCubic.transform((q / 0.7).clamp(0.0, 1.0));
      final fade = 1 - ((q - 0.7) / 0.3).clamp(0.0, 1.0);
      // addRRect starts at the top left, going clockwise; find the bottom middle by its y.
      final bottom = _bottomMiddle(metric, size);
      final half = total / 2 * grow;
      final lit = Path()
        ..addPath(_span(metric, bottom, bottom + half), Offset.zero)
        ..addPath(_span(metric, bottom - half, bottom), Offset.zero);
      stroke(lit, fade);
    }
  }

  static double _bottomMiddle(ui.PathMetric m, Size size) {
    var best = 0.0, dist = double.infinity;
    for (var d = 0.0; d < m.length; d += 4) {
      final t = m.getTangentForOffset(d)!.position;
      final e = (t - Offset(size.width / 2, size.height)).distance;
      if (e < dist) {
        dist = e;
        best = d;
      }
    }
    return best;
  }

  static Path _span(ui.PathMetric m, double from, double to) {
    final l = m.length;
    final a = from % l, b = to % l;
    if (to - from >= l) return m.extractPath(0, l);
    if (a <= b) return m.extractPath(a, b);
    return Path()
      ..addPath(m.extractPath(a, l), Offset.zero)
      ..addPath(m.extractPath(0, b), Offset.zero);
  }

  @override
  bool shouldRepaint(_EdgePainter old) => old.accent != accent;
}

/// A soft dark band behind the status bar, for bright wallpapers (Style (CMF) → Status bar shade). A Stack child.
class TetrisStatusScrim extends ConsumerWidget {
  const TetrisStatusScrim({super.key, this.show = true});

  /// False while an app is open: its own colour is behind the bar then.
  final bool show;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final on = show && tetrisStatusScrim.watch(ref);
    final height = MediaQuery.paddingOf(context).top + 88;
    // Denial's burn-in shift moves the bar a few pixels; reach past the edges so no bright row shows.
    return Positioned(
      top: -8,
      left: -8,
      right: -8,
      height: height + 8,
      child: IgnorePointer(
        child: AnimatedOpacity(
          opacity: on ? 1 : 0,
          duration: const Duration(milliseconds: 250),
          child: const DecoratedBox(
            decoration: BoxDecoration(
              gradient: LinearGradient(
                begin: Alignment.topCenter,
                end: Alignment.bottomCenter,
                colors: [Color(0xA6000000), Color(0x66000000), Color(0x00000000)],
                stops: [0, 0.45, 1],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Home's backdrop: the lock photo, under home's own scrim, when Photo with depth is on.
class TetrisHomePhoto extends ConsumerStatefulWidget {
  const TetrisHomePhoto({super.key, this.opacity});

  final Animation<double>? opacity;

  @override
  ConsumerState<TetrisHomePhoto> createState() => _TetrisHomePhotoState();
}

class _TetrisHomePhotoState extends ConsumerState<TetrisHomePhoto> {
  void _changed() {
    if (mounted) setState(() {});
  }

  @override
  void initState() {
    super.initState();
    _HomePhoto.listeners.add(_changed);
  }

  @override
  void dispose() {
    _HomePhoto.listeners.remove(_changed);
    _sync?.close();
    super.dispose();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync ??= ref.listenManual<Color?>(_wantedDenialAccent, (before, now) {
      final settings = ref.read(shellSettingsProvider.notifier);
      final current = ref.read(shellSettingsProvider).appearance.customAccentColor;
      // Wallpaper mode: Denial's accent becomes the photo's colour. Leaving it: back to our orange.
      final target = now ?? (before != null ? _accents['orange']! : null);
      if (target != null && target.toARGB32() != current.toARGB32()) settings.setCustomAccentColor(target);
    }, fireImmediately: true);
  }

  ProviderSubscription<Color?>? _sync;

  @override
  Widget build(BuildContext context) {
    if (!_homeLockPhoto(ref)) return const SizedBox.shrink();
    _HomePhoto.load(ref.watch(wallpaperDepthProvider), ref.watch(_lockWallProvider));
    final photo = _HomePhoto.photo;
    if (photo == null) return const SizedBox.shrink();
    final paint = CustomPaint(painter: _PhotoPainter(photo));
    final o = widget.opacity;
    return RepaintBoundary(child: o == null ? paint : FadeTransition(opacity: o, child: paint));
  }
}

class _PhotoPainter extends CustomPainter {
  _PhotoPainter(this.photo);

  final ui.Image photo;

  @override
  void paint(Canvas canvas, Size size) {
    final (src, dst) = _HomePhoto.cover(photo, size);
    canvas.drawImageRect(photo, src, dst, Paint()..filterQuality = FilterQuality.medium);
  }

  @override
  bool shouldRepaint(_PhotoPainter old) => old.photo != photo;
}

/// Over the home clock: the photo again where the mask marks the subject, placed in screen space so it
/// lines up with the backdrop wherever the clock tile is.
class _HomeSubject extends ConsumerStatefulWidget {
  const _HomeSubject();

  @override
  ConsumerState<_HomeSubject> createState() => _HomeSubjectState();
}

class _HomeSubjectState extends ConsumerState<_HomeSubject> {
  void _changed() {
    if (mounted) setState(() {});
  }

  @override
  void initState() {
    super.initState();
    _HomePhoto.listeners.add(_changed);
  }

  @override
  void dispose() {
    _HomePhoto.listeners.remove(_changed);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    _HomePhoto.load(ref.watch(wallpaperDepthProvider), ref.watch(_lockWallProvider));
    final photo = _HomePhoto.photo, mask = _HomePhoto.mask;
    // Home's edit mode shows pages small (in a FittedBox) over the full-size photo: nowhere it lines up.
    if (photo == null || mask == null || context.findAncestorWidgetOfExactType<FittedBox>() != null) {
      return const SizedBox.shrink();
    }
    final box = IgnorePointer(child: _SubjectBox(photo, mask, MediaQuery.sizeOf(context), null));
    // A page swipe would carry a copy of the subject along with the clock: hide it until the page settles.
    final moving = Scrollable.maybeOf(context, axis: Axis.horizontal)?.position.isScrollingNotifier;
    if (moving == null) return box;
    return ValueListenableBuilder<bool>(
      valueListenable: moving,
      child: box,
      builder: (context, scrolling, child) => scrolling ? const SizedBox.shrink() : child!,
    );
  }
}

class _SubjectBox extends LeafRenderObjectWidget {
  const _SubjectBox(this.photo, this.mask, this.screen, this.scroll);

  final ui.Image photo;
  final ui.Image mask;
  final Size screen;
  final Listenable? scroll;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderSubject(photo, mask, screen)..scroll = scroll;

  @override
  void updateRenderObject(BuildContext context, _RenderSubject r) => r
    ..photo = photo
    ..mask = mask
    ..screen = screen
    ..scroll = scroll
    ..markNeedsPaint();
}

class _RenderSubject extends RenderBox {
  _RenderSubject(this.photo, this.mask, this.screen);

  ui.Image photo;
  ui.Image mask;
  Size screen;

  Listenable? _scroll;
  set scroll(Listenable? value) {
    if (value == _scroll) return;
    if (attached) _scroll?.removeListener(markNeedsPaint);
    _scroll = value;
    if (attached) _scroll?.addListener(markNeedsPaint);
  }

  @override
  void attach(PipelineOwner owner) {
    super.attach(owner);
    _scroll?.addListener(markNeedsPaint);
  }

  @override
  void detach() {
    _scroll?.removeListener(markNeedsPaint);
    super.detach();
  }

  @override
  bool get sizedByParent => true;

  @override
  Size computeDryLayout(BoxConstraints constraints) => constraints.biggest;

  @override
  void paint(PaintingContext context, Offset offset) {
    // Where this box is on screen, so the photo's pixels land where the backdrop has them.
    final g = localToGlobal(Offset.zero);
    final canvas = context.canvas;
    final area = offset & size;
    canvas
      ..save()
      ..clipRect(area)
      ..translate(offset.dx - g.dx, offset.dy - g.dy);
    final screenArea = Offset.zero & screen;
    canvas.saveLayer(screenArea, Paint());
    final (ps, pd) = _HomePhoto.cover(photo, screen);
    canvas.drawImageRect(photo, ps, pd, Paint()..filterQuality = FilterQuality.medium);
    // Home's scrim, as over the backdrop, so the subject matches it.
    canvas.drawRect(screenArea, Paint()..color = const Color(0x14000000));
    final (ms, md) = _HomePhoto.cover(mask, screen);
    canvas.drawImageRect(mask, ms, md, Paint()..blendMode = BlendMode.dstIn..filterQuality = FilterQuality.medium);
    canvas
      ..restore()
      ..restore();
  }
}

/// The status battery; while charging its empty cells fill one by one, over and over, up to full.
class _ChargingBattery extends StatefulWidget {
  const _ChargingBattery({required this.capacity, required this.charging, required this.pitch, required this.color});

  final int? capacity;
  final bool charging;
  final double pitch;
  final Color color;

  @override
  State<_ChargingBattery> createState() => _ChargingBatteryState();
}

class _ChargingBatteryState extends State<_ChargingBattery> {
  Timer? _timer;
  int _step = 0;

  void _sync() {
    if (widget.charging && _timer == null) {
      _timer = _burst(const Duration(milliseconds: 260), (_) => setState(() => _step++));
    } else if (!widget.charging) {
      _timer?.cancel();
      _timer = null;
      _step = 0;
    }
  }

  @override
  void initState() {
    super.initState();
    _sync();
  }

  @override
  void didUpdateWidget(_ChargingBattery old) {
    super.didUpdateWidget(old);
    _sync();
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final fill = widget.capacity == null ? 0 : (widget.capacity! / 10).round().clamp(0, 10);
    // Fill plus a growing run of extra cells; a pause at full before it starts over.
    final extra = fill >= 10 || !widget.charging ? 0 : math.min(_step % (12 - fill), 10 - fill);
    final g = _battery(fill * 10 + extra * 10);
    return CustomPaint(
      size: Size(g.first.length * widget.pitch, g.length * widget.pitch),
      painter: _DotPainter(g, pitch: widget.pitch, lit: widget.color),
    );
  }
}

/// A weather icon 11×11 dots that moves: the sun's rays shimmer round, clouds drift, rain and snow fall,
/// lightning flashes, fog slides, stars twinkle. Eight frames a second; still while [animate] is off.
class _WeatherIcon extends StatefulWidget {
  const _WeatherIcon({required this.weather, required this.pitch, required this.accent, required this.animate});

  final HomeWeatherInfo weather;
  final double pitch;
  final Color accent;
  final bool animate;

  @override
  State<_WeatherIcon> createState() => _WeatherIconState();
}

class _WeatherIconState extends State<_WeatherIcon> {
  Timer? _timer;
  int _frame = 0;

  void _sync() {
    if (widget.animate && _timer == null) {
      _timer = _burst(const Duration(milliseconds: 125), (_) => setState(() => _frame++));
    } else if (!widget.animate) {
      _timer?.cancel();
      _timer = null;
    }
  }

  @override
  void initState() {
    super.initState();
    _sync();
  }

  @override
  void didUpdateWidget(_WeatherIcon old) {
    super.didUpdateWidget(old);
    _sync();
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final w = widget.weather;
    return CustomPaint(
      size: Size.square(widget.pitch * 11),
      painter: _WeatherPainter(_weatherFrame(w.condition.name, w.isDay, _frame, widget.accent), widget.pitch),
    );
  }
}

typedef _WDot = (int, int, Color);

const _cloud = ['.....###...', '..##.#####.', '.#########.', '###########', '###########', '.#########.'];

/// The dots of one frame of a weather icon on an 11×11 grid, [f] counting eighths of a second.
List<_WDot> _weatherFrame(String condition, bool day, int f, Color accent) {
  final out = <(int, int), Color>{};
  void put(int x, int y, Color c) {
    if (x >= 0 && x < 11 && y >= 0 && y < 11) out[(x, y)] = c;
  }

  Color fade(Color c, double a) => c.withValues(alpha: c.a * a.clamp(0.0, 1.0));
  double pulse(double phase, double period) => 0.5 + 0.5 * math.sin(2 * math.pi * (f / period + phase));

  void sun(double cx, double cy, double disk, double ray) {
    for (var y = 0; y < 11; y++) {
      for (var x = 0; x < 11; x++) {
        if ((x - cx) * (x - cx) + (y - cy) * (y - cy) <= disk * disk) put(x, y, accent);
      }
    }
    for (var k = 0; k < 8; k++) {
      final a = k * math.pi / 4;
      // A brightness wave running round the rays.
      final c = fade(accent, 0.25 + 0.75 * pulse(-k / 8, 16));
      put((cx + ray * math.cos(a)).round(), (cy + ray * math.sin(a)).round(), c);
      if (k.isEven) put((cx + (ray + 1) * math.cos(a)).round(), (cy + (ray + 1) * math.sin(a)).round(), fade(c, 0.6));
    }
  }

  void cloud(int dx, int dy, Color c) {
    for (var y = 0; y < _cloud.length; y++) {
      for (var x = 0; x < 11; x++) {
        if (_cloud[y][x] == '#') put(x + dx, y + dy, c);
      }
    }
  }

  int drift(double period, int amp) => (amp * math.sin(2 * math.pi * f / period)).round();

  void fall(List<int> columns, int top, int span, double speed, {bool flakes = false}) {
    for (final (i, x) in columns.indexed) {
      final p = (f * speed + i * span / columns.length * 1.7) % span;
      final y = top + p.floor();
      final sway = flakes ? (math.sin(f / 4 + i) * 0.8).round() : 0;
      put(x + sway, y, fade(_white, 0.9));
      if (!flakes) put(x, y - 1, fade(_white, 0.35));
    }
  }

  switch (condition) {
    case 'clear' when day:
      sun(5, 5, 2.3, 4.2);
    case 'clear':
      // A crescent: one disc less another, and twinkling stars.
      for (var y = 0; y < 11; y++) {
        for (var x = 0; x < 11; x++) {
          final inA = (x - 4.5) * (x - 4.5) + (y - 5.5) * (y - 5.5) <= 3.6 * 3.6;
          final inB = (x - 6.5) * (x - 6.5) + (y - 4.0) * (y - 4.0) <= 3.2 * 3.2;
          if (inA && !inB) put(x, y, _white);
        }
      }
      for (final (i, (x, y)) in [(9, 1), (8, 7), (10, 4), (6, 0)].indexed) {
        put(x, y, fade(accent, 0.15 + 0.85 * pulse(i * 0.27, 13 + i * 3)));
      }
    case 'partlyCloudy':
      if (day) {
        sun(7, 3, 1.5, 3.0);
      } else {
        for (final (i, (x, y)) in [(8, 1), (10, 3), (6, 0)].indexed) {
          put(x, y, fade(accent, 0.15 + 0.85 * pulse(i * 0.3, 12)));
        }
      }
      for (var y = 5; y < 11; y++) {
        for (var x = 0; x < 11; x++) {
          out.remove((x, y));
        }
      }
      cloud(drift(40, 1) - 1, 4, _white);
    case 'cloudy':
      cloud(drift(48, 1) + 1, 0, fade(_white, 0.3));
      cloud(-drift(36, 1), 4, _white);
    case 'fog':
      for (var row = 0; row < 4; row++) {
        final shift = (row.isEven ? f : -f) ~/ 3;
        for (var x = 0; x < 11; x++) {
          if ((x + shift) % 6 != 5) put(x, 2 + row * 2, fade(_white, row.isEven ? 0.9 : 0.5));
        }
      }
    case 'drizzle':
      cloud(0, 0, _white);
      fall([2, 5, 8], 7, 4, 0.5);
    case 'rain':
      cloud(0, 0, _white);
      fall([1, 3, 5, 7, 9], 7, 4, 0.9);
    case 'snow':
      cloud(0, 0, _white);
      fall([2, 5, 8, 4], 7, 4, 0.35, flakes: true);
    case 'storm':
      cloud(0, 0, _white);
      fall([1, 9], 7, 4, 0.9);
      // Lightning: two quick flashes, then a pause.
      final beat = f % 24;
      if (beat < 2 || beat == 4) {
        for (final (x, y) in [(6, 5), (5, 6), (4, 7), (5, 7), (6, 7), (5, 8), (4, 9), (3, 10)]) {
          put(x, y, accent);
        }
      }
    default:
      for (final (y, row) in _font['?']!.indexed) {
        for (var x = 0; x < 5; x++) {
          if (row[x] == '#') put(x + 3, y + 2, _white);
        }
      }
  }
  return [for (final e in out.entries) (e.key.$1, e.key.$2, e.value)];
}

class _WeatherPainter extends CustomPainter {
  _WeatherPainter(this.dots, this.pitch);

  final List<_WDot> dots;
  final double pitch;

  @override
  void paint(Canvas canvas, Size size) {
    final r = pitch * 0.34;
    final halo = Paint()
      ..color = const Color(0xA0000000)
      ..maskFilter = MaskFilter.blur(BlurStyle.normal, pitch * 0.45);
    final dot = Paint();
    for (final (x, y, _) in dots) {
      canvas.drawCircle(Offset((x + 0.5) * pitch, (y + 0.5) * pitch), r * 1.7, halo);
    }
    for (final (x, y, c) in dots) {
      dot.color = c;
      canvas.drawCircle(Offset((x + 0.5) * pitch, (y + 0.5) * pitch), r, dot);
    }
  }

  @override
  bool shouldRepaint(_WeatherPainter old) => true;
}

/// Paints [glyph] ('#' lit, anything else unlit) as round dots [pitch] apart.
/// '.' is drawn [unlit] (or not at all); a digit is lit up to [level] and drawn [dim] above it;
/// 'a' takes [accent].
class _DotPainter extends CustomPainter {
  _DotPainter(this.glyph, {required this.pitch, required this.lit, this.unlit, this.level = 0, this.accent, this.dim});

  final List<String> glyph;
  final double pitch;
  final Color lit;
  final Color? unlit;
  final int level;
  final Color? accent;
  final Color? dim;

  @override
  void paint(Canvas canvas, Size size) {
    final on = Paint()..color = lit;
    final off = unlit == null ? null : (Paint()..color = unlit!);
    final hi = Paint()..color = accent ?? lit;
    final faint = dim == null ? null : (Paint()..color = dim!);
    // A clear gap between dots, so they read as dots at arm's length.
    final r = pitch * 0.32;
    // A soft dark halo under lit dots keeps them legible over a bright photo; on black it does not show.
    final halo = Paint()
      ..color = const Color(0xA0000000)
      ..maskFilter = MaskFilter.blur(BlurStyle.normal, pitch * 0.45);
    for (final shade in [true, false]) {
      for (var y = 0; y < glyph.length; y++) {
        final row = glyph[y];
        for (var x = 0; x < row.length; x++) {
          final c = row[x];
          final d = int.tryParse(c);
          final paint = c == '#' ? on : c == 'a' ? hi : d != null ? (d <= level ? on : faint) : off;
          if (paint == null || (shade && paint == off)) continue;
          final at = Offset((x + 0.5) * pitch, (y + 0.5) * pitch);
          canvas.drawCircle(at, shade ? r * 1.7 : r, shade ? halo : paint);
        }
      }
    }
  }

  @override
  bool shouldRepaint(_DotPainter old) =>
      old.pitch != pitch ||
      old.lit != lit ||
      old.unlit != unlit ||
      old.level != level ||
      old.accent != accent ||
      old.dim != dim ||
      !_same(old.glyph, glyph);

  static bool _same(List<String> a, List<String> b) {
    if (a.length != b.length) return false;
    for (var i = 0; i < a.length; i++) {
      if (a[i] != b[i]) return false;
    }
    return true;
  }
}

/// [s] in the 5×7 font, one column between letters; unknown letters as blanks.
List<String> _text(String s) {
  final rows = List.filled(7, '');
  var first = true;
  for (final c in s.toUpperCase().split('')) {
    final g = _font[c] ?? _font[' ']!;
    for (var y = 0; y < 7; y++) {
      rows[y] += (first ? '' : '.') + g[y];
    }
    first = false;
  }
  return rows;
}

/// A battery 13 dots wide, filled from the left in tenths, every inner row alike; an empty outline when the level is unknown.
List<String> _battery(int? capacity) {
  final fill = capacity == null ? 0 : (capacity / 10).round().clamp(0, 10);
  final inner = '#' * fill + '.' * (10 - fill);
  return [
    '############.',
    '#$inner#.',
    '#$inner##',
    '#$inner##',
    '#$inner##',
    '#$inner#.',
    '############.',
  ];
}

const _lockGlyph = [
  '..###....',
  '.#...#...',
  '.#...#...',
  '#######..',
  '###.###..',
  '###.###..',
  '#######..',
  '.........',
  '.........',
];

const _bolt = ['...#.', '..#..', '.#...', '#####', '...#.', '..#..', '.#...'];

const Map<String, List<String>> _font = {
  ' ': ['...', '...', '...', '...', '...', '...', '...'],
  ':': ['.', '.', '#', '.', '#', '.', '.'],
  '°': ['.#.', '#.#', '.#.', '...', '...', '...', '...'],
  '-': ['...', '...', '...', '###', '...', '...', '...'],
  '.': ['.', '.', '.', '.', '.', '.', '#'],
  ',': ['.', '.', '.', '.', '.', '#', '#'],
  "'": ['#', '#', '.', '.', '.', '.', '.'],
  '!': ['#', '#', '#', '#', '#', '.', '#'],
  '?': ['.###.', '#...#', '....#', '...#.', '..#..', '.....', '..#..'],
  '/': ['....#', '...#.', '...#.', '..#..', '.#...', '.#...', '#....'],
  '&': ['.##..', '#..#.', '.##..', '.#.#.', '#...#', '#..#.', '.##.#'],
  '>': ['#....', '##...', '###..', '####.', '###..', '##...', '#....'],
  '=': ['.....', '##.##', '##.##', '##.##', '##.##', '##.##', '.....'],
  '%': ['##..#', '##.#.', '...#.', '..#..', '.#...', '.#.##', '#..##'],
  '0': ['.###.', '#...#', '#...#', '#...#', '#...#', '#...#', '.###.'],
  '1': ['..#..', '.##..', '..#..', '..#..', '..#..', '..#..', '.###.'],
  '2': ['.###.', '#...#', '....#', '...#.', '..#..', '.#...', '#####'],
  '3': ['.###.', '#...#', '....#', '..##.', '....#', '#...#', '.###.'],
  '4': ['...#.', '..##.', '.#.#.', '#..#.', '#####', '...#.', '...#.'],
  '5': ['#####', '#....', '####.', '....#', '....#', '#...#', '.###.'],
  '6': ['..##.', '.#...', '#....', '####.', '#...#', '#...#', '.###.'],
  '7': ['#####', '....#', '...#.', '..#..', '.#...', '.#...', '.#...'],
  '8': ['.###.', '#...#', '#...#', '.###.', '#...#', '#...#', '.###.'],
  '9': ['.###.', '#...#', '#...#', '.####', '....#', '...#.', '.##..'],
  'A': ['.###.', '#...#', '#...#', '#####', '#...#', '#...#', '#...#'],
  'B': ['####.', '#...#', '#...#', '####.', '#...#', '#...#', '####.'],
  'C': ['.###.', '#...#', '#....', '#....', '#....', '#...#', '.###.'],
  'D': ['####.', '#...#', '#...#', '#...#', '#...#', '#...#', '####.'],
  'E': ['#####', '#....', '#....', '####.', '#....', '#....', '#####'],
  'F': ['#####', '#....', '#....', '####.', '#....', '#....', '#....'],
  'G': ['.###.', '#...#', '#....', '#.###', '#...#', '#...#', '.####'],
  'H': ['#...#', '#...#', '#...#', '#####', '#...#', '#...#', '#...#'],
  'I': ['###', '.#.', '.#.', '.#.', '.#.', '.#.', '###'],
  'J': ['..###', '...#.', '...#.', '...#.', '...#.', '#..#.', '.##..'],
  'K': ['#...#', '#..#.', '#.#..', '##...', '#.#..', '#..#.', '#...#'],
  'L': ['#....', '#....', '#....', '#....', '#....', '#....', '#####'],
  'M': ['#...#', '##.##', '#.#.#', '#.#.#', '#...#', '#...#', '#...#'],
  'N': ['#...#', '#...#', '##..#', '#.#.#', '#..##', '#...#', '#...#'],
  'O': ['.###.', '#...#', '#...#', '#...#', '#...#', '#...#', '.###.'],
  'P': ['####.', '#...#', '#...#', '####.', '#....', '#....', '#....'],
  'Q': ['.###.', '#...#', '#...#', '#...#', '#.#.#', '#..#.', '.##.#'],
  'R': ['####.', '#...#', '#...#', '####.', '#.#..', '#..#.', '#...#'],
  'S': ['.####', '#....', '#....', '.###.', '....#', '....#', '####.'],
  'T': ['#####', '..#..', '..#..', '..#..', '..#..', '..#..', '..#..'],
  'U': ['#...#', '#...#', '#...#', '#...#', '#...#', '#...#', '.###.'],
  'V': ['#...#', '#...#', '#...#', '#...#', '#...#', '.#.#.', '..#..'],
  'W': ['#...#', '#...#', '#...#', '#.#.#', '#.#.#', '#.#.#', '.#.#.'],
  'X': ['#...#', '#...#', '.#.#.', '..#..', '.#.#.', '#...#', '#...#'],
  'Y': ['#...#', '#...#', '.#.#.', '..#..', '..#..', '..#..', '..#..'],
  'Z': ['#####', '....#', '...#.', '..#..', '.#...', '#....', '#####'],
};


/// Android notifications that take a reply, as the quick-reply app lists them (tetris-reply.service copies
/// the list here). Read once a second: cheap, and it draws no frames.
final _replyableProvider = StreamProvider<List<Map<String, dynamic>>>((ref) async* {
  final file = File('/run/user/1000/tetris-reply/replyable.json');
  var last = '';
  var list = const <Map<String, dynamic>>[];
  while (true) {
    try {
      final text = file.existsSync() ? file.readAsStringSync() : '[]';
      if (text != last) {
        last = text;
        list = (jsonDecode(text) as List).cast<Map<String, dynamic>>();
        yield list;
      }
    } catch (_) {
      // A half-written file: try again next second.
    }
    await Future<void>.delayed(const Duration(seconds: 1));
  }
});

/// The reply key for [n]: same app label and title (or conversation title); else the app's only one.
String? _replyKeyFor(List<Map<String, dynamic>> list, DesktopNotification n) {
  final mine = list.where((e) => e['app'] == n.appName).toList();
  for (final e in mine) {
    if (e['title'] == n.summary || e['conversation'] == n.summary) return e['key'] as String?;
  }
  return mine.length == 1 ? mine.first['key'] as String? : null;
}

/// True while a quick reply is being typed in the shade: opening the keyboard then leaves the shade open
/// (fork.py patches ReferenceShellController.openEdgePanel), else the field would close with it.
bool tetrisShadeTyping = false;

/// Sends one reply through tetris-reply.service; true when the app took it.
Future<bool> _sendReply(String key, String text) async {
  try {
    final socket = await Socket.connect(InternetAddress('/run/user/1000/tetris-reply/sock', type: InternetAddressType.unix), 0)
        .timeout(const Duration(seconds: 3));
    socket.write('${jsonEncode({'key': key, 'text': text})}\n');
    await socket.flush();
    final answer = await utf8.decoder.bind(socket).join().timeout(const Duration(seconds: 20));
    socket.destroy();
    return answer.trim() == 'ok';
  } catch (_) {
    return false;
  }
}

/// [child] (a notification card) with a Reply field under it, when Android lets that notification be answered.
class TetrisQuickReply extends ConsumerStatefulWidget {
  const TetrisQuickReply({super.key, required this.notification, required this.enabled, required this.child});

  final DesktopNotification notification;
  final bool enabled;
  final Widget child;

  @override
  ConsumerState<TetrisQuickReply> createState() => _TetrisQuickReplyState();
}

class _TetrisQuickReplyState extends ConsumerState<TetrisQuickReply> {
  final _text = TextEditingController();
  final _focus = FocusNode();
  String? _status; // 'sending', 'sent', 'failed'

  @override
  void initState() {
    super.initState();
    // Set before the keyboard opens (the tap focuses first), so the shade stays.
    _focus.addListener(() => tetrisShadeTyping = _focus.hasFocus);
  }

  @override
  void dispose() {
    if (_focus.hasFocus) tetrisShadeTyping = false;
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  Future<void> _send(String key) async {
    final text = _text.text.trim();
    if (text.isEmpty || _status == 'sending') return;
    setState(() => _status = 'sending');
    final ok = await _sendReply(key, text);
    if (!mounted) return;
    setState(() {
      _status = ok ? 'sent' : 'failed';
      if (ok) _text.clear();
    });
    if (ok) _focus.unfocus();
  }

  @override
  Widget build(BuildContext context) {
    if (!widget.enabled || !tetrisQuickReply.watch(ref)) return widget.child;
    if (ref.watch(referenceShellProvider.select((s) => s.locked))) return widget.child;
    final key = _replyKeyFor(ref.watch(_replyableProvider).value ?? const [], widget.notification);
    if (key == null) return widget.child;
    final accent = _accentOf(ref);
    const label = TextStyle(color: Color(0xFFFFFFFF), fontSize: 15);
    final hint = switch (_status) {
      'sent' => 'Sent. Reply again',
      'failed' => 'Could not send. Try again',
      _ => 'Reply',
    };
    final row = Container(
      padding: const EdgeInsets.only(left: 14, right: 4),
      decoration: BoxDecoration(color: const Color(0x33FFFFFF), borderRadius: BorderRadius.circular(22)),
      child: Row(
        children: [
          Expanded(
            child: Material(
              type: MaterialType.transparency,
              child: TextField(
                controller: _text,
                focusNode: _focus,
                style: label,
                cursorColor: accent,
                maxLines: 1,
                textInputAction: TextInputAction.send,
                decoration: InputDecoration.collapsed(
                  hintText: hint,
                  hintStyle: TextStyle(color: _status == 'failed' ? accent : const Color(0x80FFFFFF), fontSize: 15),
                ),
                onSubmitted: (_) => _send(key),
              ),
            ),
          ),
          GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: () => _send(key),
            child: Padding(
              padding: const EdgeInsets.all(10),
              child: _status == 'sending'
                  ? TetrisDotText('...', height: 12, color: accent, stock: const Text('...'))
                  : TetrisDotText('>', height: 14, color: accent, stock: Text('Send', style: label.copyWith(color: accent))),
            ),
          ),
        ],
      ),
    );
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        widget.child,
        Padding(padding: const EdgeInsets.fromLTRB(16, 0, 16, 12), child: row),
      ],
    );
  }
}


/// Sends one line to tetris-reply.service (the root helper for Android); true on "ok".
Future<bool> _helper(Map<String, Object> request) async {
  try {
    final socket = await Socket.connect(InternetAddress('/run/user/1000/tetris-reply/sock', type: InternetAddressType.unix), 0)
        .timeout(const Duration(seconds: 3));
    socket.write('${jsonEncode(request)}\n');
    await socket.flush();
    final answer = await utf8.decoder.bind(socket).join().timeout(const Duration(seconds: 20));
    socket.destroy();
    return answer.trim() == 'ok';
  } catch (_) {
    return false;
  }
}

/// Beside Denial's volume capsule while it shows: the sound mode (tap cycles Sound, Vibrate, Silent) and
/// a button that opens sliders for each kind of sound, as on Android.
class TetrisVolumeExtras extends ConsumerStatefulWidget {
  const TetrisVolumeExtras({super.key, required this.rest, required this.shown, required this.onUse, required this.onHold});

  /// The capsule at rest; the buttons sit left of its top, the sheet left of it.
  final Rect rest;
  final bool shown;

  /// Called on every touch, so the pop-up stays.
  final VoidCallback onUse;

  /// True while the sheet is open: the capsule stays until it closes.
  final ValueChanged<bool> onHold;

  @override
  ConsumerState<TetrisVolumeExtras> createState() => _TetrisVolumeExtrasState();
}

class _TetrisVolumeExtrasState extends ConsumerState<TetrisVolumeExtras> {
  bool _sheet = false;
  Timer? _idle;

  @override
  void dispose() {
    _idle?.cancel();
    super.dispose();
  }

  void _sheetOpen(bool open) {
    setState(() => _sheet = open);
    widget.onHold(open);
    _idle?.cancel();
    if (open) _idle = Timer(const Duration(seconds: 6), () => mounted ? _sheetOpen(false) : null);
  }

  void _touch() {
    widget.onUse();
    if (_sheet) {
      _idle?.cancel();
      _idle = Timer(const Duration(seconds: 6), () => mounted ? _sheetOpen(false) : null);
    }
  }


  @override
  Widget build(BuildContext context) {
    final visible = widget.shown || _sheet;
    final accent = _accentOf(ref);
    final mode = tetrisSoundMode.watch(ref);
    const modes = ['ring', 'vibrate', 'silent'];
    const names = {'ring': 'SOUND', 'vibrate': 'VIBRATE', 'silent': 'SILENT'};
    const glyphs = {'ring': _bellGlyph, 'vibrate': _vibrateGlyph, 'silent': _silentGlyph};
    Widget button(Widget child, VoidCallback onTap, {bool lit = false}) => GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: () {
            onTap();
            _touch();
          },
          child: Container(
            width: 52,
            height: 52,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: lit ? accent : const Color(0x8C000000),
              shape: BoxShape.circle,
              border: Border.all(color: const Color(0x24FFFFFF)),
            ),
            child: child,
          ),
        );
    final r = widget.rest;
    return IgnorePointer(
      ignoring: !visible,
      child: AnimatedOpacity(
        opacity: visible ? 1 : 0,
        duration: const Duration(milliseconds: 180),
        child: Stack(
          children: [
            Positioned(
              right: MediaQuery.sizeOf(context).width - r.left + 12,
              top: r.top,
              child: Column(
                children: [
                  button(
                    CustomPaint(
                      size: const Size(28, 28),
                      painter: _DotPainter(glyphs[mode]!, pitch: 4, lit: mode == 'ring' ? const Color(0xFF111111) : const Color(0xFFFFFFFF)),
                    ),
                    () {
                      final next = modes[(modes.indexOf(mode) + 1) % modes.length];
                      tetrisSoundMode.save(ref, next);
                      ref.read(hapticsServiceProvider).play(next == 'vibrate' ? HapticKind.heavyClick : HapticKind.tick);
                      const ringer = {'ring': 'NORMAL', 'vibrate': 'VIBRATE', 'silent': 'SILENT'};
                      _helper({'ringer': ringer[next]!});
                    },
                    lit: mode == 'ring',
                  ),
                  const SizedBox(height: 6),
                  TetrisDotText(names[mode]!, height: 9, color: const Color(0xCCFFFFFF), stock: Text(names[mode]!)),
                  const SizedBox(height: 14),
                  button(
                    TetrisDotText('...', height: 10, color: const Color(0xFFFFFFFF), stock: const Text('...')),
                    () => _sheetOpen(!_sheet),
                    lit: false,
                  ),
                ],
              ),
            ),
            if (_sheet)
              Positioned(
                right: MediaQuery.sizeOf(context).width - r.left + 76,
                top: r.top,
                width: 250,
                child: Listener(
                  onPointerDown: (_) => _touch(),
                  child: Container(
                    padding: const EdgeInsets.fromLTRB(16, 14, 16, 8),
                    decoration: BoxDecoration(
                      color: const Color(0xF2101010),
                      borderRadius: BorderRadius.circular(24),
                      border: Border.all(color: const Color(0x24FFFFFF)),
                    ),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        for (final (label, option, stream) in [
                          ('NOTIFICATIONS', tetrisVolNotify, 5),
                          ('RINGTONE', tetrisVolRing, 2),
                          ('ALARM', tetrisVolAlarm, 4),
                          ('CALLS', tetrisVolCall, 0),
                        ])
                          _DotSlider(
                            label: label,
                            value: option.watch(ref) / 100,
                            accent: accent,
                            onChanged: (v) => option.save(ref, (v * 100).roundToDouble()),
                            onDone: (v) {
                              _helper({'volume': [stream, v]});
                              if (stream == 5 && mode == 'ring') _play('notify', tetrisNotifySound.read(ref.read(shellSettingsProvider)), v);
                            },
                          ),
                      ],
                    ),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }
}

/// A label over a row of 16 dots; drag or tap along it.
class _DotSlider extends StatelessWidget {
  const _DotSlider({required this.label, required this.value, required this.accent, required this.onChanged, required this.onDone});

  final String label;
  final double value;
  final Color accent;
  final ValueChanged<double> onChanged;
  final ValueChanged<double> onDone;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              TetrisDotText(label, height: 9, color: const Color(0xCCFFFFFF), stock: Text(label)),
              const Spacer(),
              TetrisDotText('${(value * 100).round()}', height: 9, color: accent, stock: Text('${(value * 100).round()}')),
            ],
          ),
          const SizedBox(height: 6),
          LayoutBuilder(
            builder: (context, box) {
              double at(Offset p) => (p.dx / box.maxWidth).clamp(0.0, 1.0);
              return GestureDetector(
                behavior: HitTestBehavior.opaque,
                onTapUp: (d) {
                  onChanged(at(d.localPosition));
                  onDone(at(d.localPosition));
                },
                onHorizontalDragUpdate: (d) => onChanged(at(d.localPosition)),
                onHorizontalDragEnd: (_) => onDone(value),
                child: SizedBox(
                  height: 26,
                  width: box.maxWidth,
                  child: CustomPaint(painter: _SliderDots(value, accent)),
                ),
              );
            },
          ),
        ],
      ),
    );
  }
}

class _SliderDots extends CustomPainter {
  _SliderDots(this.value, this.accent);

  final double value;
  final Color accent;

  @override
  void paint(Canvas canvas, Size size) {
    const n = 16;
    final pitch = size.width / n;
    final lit = (value * n).round();
    final paint = Paint();
    for (var i = 0; i < n; i++) {
      paint.color = i < lit ? accent : const Color(0x33FFFFFF);
      canvas.drawCircle(Offset((i + 0.5) * pitch, size.height / 2), pitch * (i < lit ? 0.36 : 0.28), paint);
    }
  }

  @override
  bool shouldRepaint(_SliderDots old) => old.value != value || old.accent != accent;
}

const _bellGlyph = ['..#..', '.###.', '.###.', '.###.', '#####', '.....', '..#..'];
const _vibrateGlyph = ['#.#.#', '#.#.#', '..#..', '#.#.#', '..#..', '#.#.#', '#.#.#'];
const _silentGlyph = ['#.#..', '.###.', '.##..', '.#.#.', '####.', '.....', '..#.#'];

/// Sends one line to tetris-clock.service (the alarm helper); true on "ok".
Future<bool> _clockSend(Map<String, Object> request) async {
  try {
    final socket = await Socket.connect(InternetAddress('/run/user/1000/tetris-clock/sock', type: InternetAddressType.unix), 0)
        .timeout(const Duration(seconds: 3));
    socket.write('${jsonEncode(request)}\n');
    await socket.flush();
    final answer = await utf8.decoder.bind(socket).join().timeout(const Duration(seconds: 5));
    socket.destroy();
    return answer.trim() == 'ok';
  } catch (_) {
    return false;
  }
}

/// A ringing alarm over everything, the lock screen too: the time, its label, Snooze and Stop.
/// tetris-clock.service writes /run/user/1000/tetris-clock/ringing.json while one rings; the folder is
/// watched (inotify), so nothing runs between alarms.
class TetrisAlarmRing extends ConsumerStatefulWidget {
  const TetrisAlarmRing({super.key});

  @override
  ConsumerState<TetrisAlarmRing> createState() => _TetrisAlarmRingState();
}

class _TetrisAlarmRingState extends ConsumerState<TetrisAlarmRing> {
  static const _dir = '/run/user/1000/tetris-clock';
  Map<String, dynamic>? _ringing;
  StreamSubscription<FileSystemEvent>? _watch;
  Timer? _retry;
  Timer? _tick;

  @override
  void initState() {
    super.initState();
    _follow();
  }

  void _follow() {
    if (!Directory(_dir).existsSync()) {
      _retry = Timer(const Duration(seconds: 30), _follow);
      return;
    }
    _watch = Directory(_dir).watch().listen((_) => _read(), onDone: () {
      _watch = null;
      _retry = Timer(const Duration(seconds: 5), _follow);
    });
    _read();
  }

  void _read() {
    Map<String, dynamic>? now;
    try {
      final data = jsonDecode(File('$_dir/ringing.json').readAsStringSync());
      if (data is Map<String, dynamic>) now = data;
    } catch (_) {}
    if (!mounted || (now == null) == (_ringing == null) && now?['since'] == _ringing?['since']) return;
    setState(() => _ringing = now);
    _tick?.cancel();
    // The time on screen moves only while an alarm rings.
    if (now != null) _tick = Timer.periodic(const Duration(seconds: 5), (_) => mounted ? setState(() {}) : null);
  }

  @override
  void dispose() {
    _watch?.cancel();
    _retry?.cancel();
    _tick?.cancel();
    super.dispose();
  }

  void _answer(String what) {
    ref.read(hapticsServiceProvider).play(HapticKind.heavyClick);
    setState(() => _ringing = null);
    _tick?.cancel();
    _clockSend({what: true});
  }

  @override
  Widget build(BuildContext context) {
    final ringing = _ringing;
    if (ringing == null) return const SizedBox.shrink();
    final accent = _accentOf(ref);
    final now = DateTime.now();
    final time = '${now.hour.toString().padLeft(2, '0')}:${now.minute.toString().padLeft(2, '0')}';
    final label = ((ringing['label'] as String?) ?? '').trim();
    final title = label.isEmpty ? 'ALARM' : label;
    Widget button(String text, Color fill, Color ink, String what) => GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: () => _answer(what),
          child: Container(
            width: 140,
            height: 140,
            alignment: Alignment.center,
            decoration: BoxDecoration(color: fill, shape: BoxShape.circle, border: Border.all(color: const Color(0x33FFFFFF))),
            child: TetrisDotText(text, height: 16, color: ink, stock: Text(text, style: TextStyle(color: ink, fontSize: 18))),
          ),
        );
    return Positioned.fill(
      child: ShellInputRegion(
        debugLabel: 'Alarm',
        child: Container(
          color: const Color(0xF5000000),
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              TetrisDotText(time, height: 110, color: const Color(0xFFFFFFFF),
                  stock: Text(time, style: const TextStyle(color: Color(0xFFFFFFFF), fontSize: 96))),
              const SizedBox(height: 28),
              TetrisDotText(title, height: 22, color: accent, stock: Text(title, style: TextStyle(color: accent, fontSize: 24))),
              const SizedBox(height: 140),
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceEvenly,
                children: [
                  button('SNOOZE', const Color(0xFF1C1C1C), const Color(0xFFFFFFFF), 'snooze'),
                  button('STOP', accent, const Color(0xFF111111), 'stop'),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}


/// The screenshot feedback (Power + Volume Down), as Style (CMF) → Screenshot says. Shrink: the screen, framed in the
/// accent, shrinks into a thumbnail at the bottom left, waits there 4 s and slides away; tap it for a large preview
/// with Delete, swipe it left to drop it. Dots: a wave of accent dots runs down the screen first. Flash: Denial's own.
/// deniald says when the pixels are copied; the PNG lands in ~/Pictures/Screenshots a moment later, so the frame
/// shows glass until the picture is read.
class TetrisScreenshot extends ConsumerStatefulWidget {
  const TetrisScreenshot({super.key});

  @override
  ConsumerState<TetrisScreenshot> createState() => _TetrisScreenshotState();
}

class _TetrisScreenshotState extends ConsumerState<TetrisScreenshot> with TickerProviderStateMixin {
  static const _hold = Duration(seconds: 4);

  late final _sweep = AnimationController(vsync: this, duration: const Duration(milliseconds: 520));
  late final _shrink = AnimationController(vsync: this, duration: const Duration(milliseconds: 560));
  late final _away = AnimationController(vsync: this, duration: const Duration(milliseconds: 280));
  late final _open = AnimationController(vsync: this, duration: const Duration(milliseconds: 320));
  late final _develop = AnimationController(vsync: this, duration: const Duration(milliseconds: 900));
  StreamSubscription<dynamic>? _actions;
  Timer? _leave;
  Timer? _look;
  File? _file;
  bool _showing = false;
  double _drag = 0;

  @override
  void initState() {
    super.initState();
    _actions = ref.read(denialBridgeProvider).shellActions.listen((event) {
      if (event.action == DenialShellAction.screenshotCaptured) _captured();
    });
    _sweep.addStatusListener((s) {
      if (s == AnimationStatus.completed) _shrink.forward(from: 0);
    });
    _shrink.addStatusListener((s) {
      // The countdown starts once the picture shows.
      if (s == AnimationStatus.completed && _file != null) _armLeave();
    });
    _away.addStatusListener((s) {
      if (s == AnimationStatus.completed) _reset();
    });
  }

  @override
  void dispose() {
    _actions?.cancel();
    _leave?.cancel();
    _look?.cancel();
    for (final c in [_sweep, _shrink, _away, _open, _develop]) {
      c.dispose();
    }
    super.dispose();
  }

  void _captured() {
    final style = tetrisShotStyle.read(ref.read(shellSettingsProvider));
    if (style != 'shrink' && style != 'dots') return;
    ref.read(hapticsServiceProvider).pulse();
    _leave?.cancel();
    final since = DateTime.now().subtract(const Duration(seconds: 2));
    setState(() {
      _showing = true;
      _file = null;
      _drag = 0;
    });
    _away.value = 0;
    _open.value = 0;
    _shrink.value = 0;
    if (style == 'dots') {
      _sweep.forward(from: 0);
    } else {
      _sweep.value = 1;
      _shrink.forward(from: 0);
    }
    _develop.repeat();
    _findFile(since);
  }

  /// The newest PNG written since [since]; looked for every 80 ms for 5 s.
  void _findFile(DateTime since) {
    final dir = Directory('${Platform.environment['HOME'] ?? '/home/tay'}/Pictures/Screenshots');
    var tries = 0;
    var lastLength = -1;
    _look?.cancel();
    _look = Timer.periodic(const Duration(milliseconds: 80), (t) {
      if (++tries > 63) return t.cancel();
      File? best;
      DateTime? bestAt;
      try {
        for (final e in dir.listSync()) {
          if (e is! File || !e.path.endsWith('.png')) continue;
          final at = e.lastModifiedSync();
          if (at.isAfter(since) && (bestAt == null || at.isAfter(bestAt))) {
            best = e;
            bestAt = at;
          }
        }
      } on FileSystemException {
        return;
      }
      // Read once the encoder is done: the size stops changing.
      // deniald takes about 2 s to write the PNG: read it once its size holds still.
      final length = best?.lengthSync() ?? 0;
      final settled = length > 0 && length == lastLength;
      lastLength = length;
      if (best == null || !settled) {
        if (tries > 62) _armLeave();
        return;
      }
      t.cancel();
      final file = best;
      Future<void>.delayed(const Duration(milliseconds: 120), () {
        if (!mounted || !_showing) return;
        imageCache.evict(FileImage(file));
        setState(() => _file = file);
        _develop.stop();
        if (_shrink.isCompleted) _armLeave();
      });
    });
  }

  void _armLeave() {
    _leave?.cancel();
    _leave = Timer(_hold, () {
      if (mounted && _open.value == 0) _away.forward(from: 0);
    });
  }

  void _reset() {
    _leave?.cancel();
    _look?.cancel();
    if (!mounted) return;
    setState(() {
      _showing = false;
      _file = null;
    });
    _develop.stop();
  }

  void _openPreview() {
    _leave?.cancel();
    ref.read(hapticsServiceProvider).play(HapticKind.click);
    _open.forward();
  }

  void _closePreview() {
    _open.reverse().then((_) => _armLeave());
  }

  /// Crop and markup in the Gallery (CMF) editor; the preview gets out of the way.
  void _edit() {
    final file = _file;
    if (file == null) return;
    ref.read(denialBridgeProvider).launchApplication(['tetris-gallery', '--edit', file.path]);
    _open.reverse();
    _away.forward(from: 0);
  }

  void _delete() {
    final file = _file;
    if (file != null) {
      try {
        file.deleteSync();
      } on FileSystemException {
        // Already gone.
      }
    }
    _open.reverse();
    _away.forward(from: 0);
  }

  @override
  Widget build(BuildContext context) {
    final style = ref.watch(shellSettingsProvider.select(tetrisShotStyle.read));
    if (style == 'flash') return const MobileScreenshotFlash();
    if (!_showing) return const SizedBox.shrink();
    final accent = _themeAccent(ref);
    return LayoutBuilder(builder: (context, box) {
      final size = box.biggest;
      final pad = MediaQuery.paddingOf(context);
      return AnimatedBuilder(
        animation: Listenable.merge([_sweep, _shrink, _away, _open, _develop]),
        builder: (context, _) {
          final shrink = Curves.easeInOutCubic.transform(_shrink.value);
          final open = Curves.easeOutCubic.transform(_open.value);
          final away = Curves.easeInCubic.transform(_away.value);
          final full = Offset.zero & size;
          final thumbW = size.width * 0.27;
          final thumbH = thumbW * size.height / size.width;
          final thumb = Rect.fromLTWH(20 - away * (thumbW + 40) + _drag.clamp(-1000.0, 0.0),
              size.height - pad.bottom - 96 - thumbH, thumbW, thumbH);
          final bigW = size.width * 0.82;
          final bigH = bigW * size.height / size.width;
          final big = Rect.fromLTWH((size.width - bigW) / 2, (size.height - bigH) / 2 - 40, bigW, bigH);
          final rect = Rect.lerp(Rect.lerp(full, thumb, shrink), big, open)!;
          final radius = ui.lerpDouble(ui.lerpDouble(44, 18, shrink), 24, open)!;
          // A brief light at the start, like a shutter.
          final shutter = (1 - (_shrink.value / 0.35)).clamp(0.0, 1.0) * (_sweep.value >= 1 ? 0.28 : 0.0);
          final interactive = _sweep.value >= 1 && (open > 0 || shrink >= 1);
          final Widget picture = GestureDetector(
              onTap: open > 0 ? null : _openPreview,
              onHorizontalDragUpdate: open > 0 ? null : (d) => setState(() => _drag += d.delta.dx),
              onHorizontalDragEnd: open > 0
                  ? null
                  : (d) {
                      if (_drag < -40 || d.velocity.pixelsPerSecond.dx < -300) {
                        _away.forward(from: 0);
                      } else {
                        setState(() => _drag = 0);
                      }
                    },
              child: DecoratedBox(
                position: DecorationPosition.foreground,
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(radius),
                  border: Border.all(color: accent, width: 1.5 + 1.5 * shrink),
                ),
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(radius),
                  child: _file == null
                      // Developing, like an instant photo: dark glass and dots pulsing in the accent.
                      ? CustomPaint(painter: _ShotDevelopPainter(_develop.value, accent, shrink))
                      : Image.file(_file!, fit: BoxFit.cover, gaplessPlayback: true,
                          frameBuilder: (context, child, frame, _) => AnimatedOpacity(
                              opacity: frame == null ? 0 : 1, duration: const Duration(milliseconds: 160), child: child)),
                ),
              ),
          );
          // Only the thumbnail takes touches; everywhere else the app under it does.
          final frame = Positioned.fromRect(
            rect: rect,
            child: interactive
                ? ShellInputRegion(debugLabel: 'Screenshot', child: picture)
                : IgnorePointer(child: picture),
          );
          return Stack(children: [
            if (_sweep.value < 1)
              Positioned.fill(
                child: IgnorePointer(
                  child: CustomPaint(painter: _ShotSweepPainter(_sweep.value, accent)),
                ),
              ),
            if (shutter > 0)
              Positioned.fill(child: IgnorePointer(child: ColoredBox(color: Color.fromRGBO(255, 255, 255, shutter)))),
            if (open > 0)
              Positioned.fill(
                child: ShellInputRegion(
                  debugLabel: 'Screenshot preview',
                  child: GestureDetector(
                    onTap: _closePreview,
                    child: ColoredBox(color: Color.fromRGBO(0, 0, 0, 0.7 * open)),
                  ),
                ),
              ),
            if (_sweep.value >= 1) frame,
            if (open > 0)
              Positioned(
                left: big.left,
                right: size.width - big.right,
                top: big.bottom + 20,
                child: Opacity(
                  opacity: open,
                  child: ShellInputRegion(
                    debugLabel: 'Screenshot actions',
                    child: Row(children: [
                      Expanded(child: _ShotButton('Delete', const Color(0xFF2A2A2A), const Color(0xFFFFFFFF), _delete)),
                      const SizedBox(width: 12),
                      Expanded(child: _ShotButton('Edit', const Color(0xFF2A2A2A), const Color(0xFFFFFFFF), _edit)),
                      const SizedBox(width: 12),
                      Expanded(child: _ShotButton('Done', accent, const Color(0xFF000000), _closePreview)),
                    ]),
                  ),
                ),
              ),
          ]);
        },
      );
    });
  }
}

class _ShotButton extends StatelessWidget {
  const _ShotButton(this.text, this.fill, this.ink, this.onTap);
  final String text;
  final Color fill;
  final Color ink;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => GestureDetector(
        onTap: onTap,
        child: Container(
          height: 56,
          alignment: Alignment.center,
          decoration: BoxDecoration(color: fill, borderRadius: BorderRadius.circular(28)),
          child: Text(text, style: TextStyle(color: ink, fontSize: 17, fontWeight: FontWeight.w600)),
        ),
      );
}

/// A band of accent dots running down the screen, brightest at its front, for the Dots screenshot style.
class _ShotSweepPainter extends CustomPainter {
  _ShotSweepPainter(this.t, this.accent);
  final double t;
  final Color accent;

  @override
  void paint(Canvas canvas, Size size) {
    const pitch = 22.0;
    final front = (size.height + 240) * Curves.easeInOut.transform(t) - 120;
    final paint = Paint();
    for (var y = pitch / 2; y < size.height; y += pitch) {
      final d = front - y; // above the front: fading tail; below: not reached
      if (d < -40 || d > 220) continue;
      final a = d < 0 ? (1 + d / 40) : (1 - d / 220);
      paint.color = accent.withValues(alpha: (a * 0.9).clamp(0.0, 1.0));
      final r = 2.0 + 3.0 * a;
      for (var x = pitch / 2; x < size.width; x += pitch) {
        canvas.drawCircle(Offset(x, y), r, paint);
      }
    }
  }

  @override
  bool shouldRepaint(_ShotSweepPainter old) => old.t != t || old.accent != accent;
}


/// The thumbnail while deniald still writes the PNG: dark glass and a 3×3 of accent dots pulsing one after another.
class _ShotDevelopPainter extends CustomPainter {
  _ShotDevelopPainter(this.t, this.accent, this.shown);
  final double t;
  final Color accent;
  final double shown;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(Offset.zero & size, Paint()..color = Color.fromRGBO(16, 16, 16, 0.85 * shown));
    if (shown < 0.6) return;
    final gap = size.shortestSide / 7;
    final paint = Paint();
    for (var i = 0; i < 9; i++) {
      final phase = ((t * 9 - i) % 9) / 9; // a lit dot walks through the grid
      final a = (1 - phase * 3).clamp(0.2, 1.0) * ((shown - 0.6) / 0.4);
      paint.color = accent.withValues(alpha: a);
      canvas.drawCircle(size.center(Offset((i % 3 - 1) * gap, (i ~/ 3 - 1) * gap)), gap * 0.22, paint);
    }
  }

  @override
  bool shouldRepaint(_ShotDevelopPainter old) => old.t != t || old.shown != shown || old.accent != accent;
}


/// In home's edit mode (long press on home), above Done: Wallpaper and widgets. Closed it is one button; open,
/// the wallpaper choice and the widget list, each widget with up, down and remove.
class TetrisHomeEditorPanel extends ConsumerStatefulWidget {
  const TetrisHomeEditorPanel({super.key});

  @override
  ConsumerState<TetrisHomeEditorPanel> createState() => _TetrisHomeEditorPanelState();
}

class _TetrisHomeEditorPanelState extends ConsumerState<TetrisHomeEditorPanel> {
  bool _open = false;

  static const _dim = Color(0x33FFFFFF);
  static const _white = Color(0xFFFFFFFF);

  Widget _chip(String text, {bool on = false, VoidCallback? onTap, double height = 40}) {
    final accent = _accentOf(ref);
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: onTap == null
          ? null
          : () {
              ref.read(hapticsServiceProvider).play(HapticKind.click);
              onTap();
            },
      child: Container(
        height: height,
        padding: const EdgeInsets.symmetric(horizontal: 14),
        alignment: Alignment.center,
        decoration: BoxDecoration(color: on ? accent : _dim, borderRadius: BorderRadius.circular(height / 2)),
        child: Text(text,
            style: TextStyle(
                color: on ? const Color(0xFF000000) : (onTap == null ? const Color(0x66FFFFFF) : _white),
                fontSize: 14,
                fontWeight: FontWeight.w600)),
      ),
    );
  }

  Widget _title(String text) => Padding(
        padding: const EdgeInsets.only(top: 12, bottom: 8),
        child: Text(text, style: const TextStyle(color: Color(0xB3FFFFFF), fontSize: 13, fontWeight: FontWeight.w600)),
      );

  @override
  Widget build(BuildContext context) {
    if (!_open) {
      return Padding(
        padding: const EdgeInsets.only(top: 10),
        child: _chip('Wallpaper and widgets', height: 48, onTap: () => setState(() => _open = true)),
      );
    }
    final wall = tetrisHomeWallpaper.watch(ref);
    final widgets = _homeWidgets(ref);
    final missing = [for (final k in _widgetNames.keys) if (!widgets.contains(k)) k];
    void move(int i, int by) {
      final l = [...widgets];
      final k = l.removeAt(i);
      l.insert(i + by, k);
      _saveHomeWidgets(ref, l);
    }

    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _title('Wallpaper'),
        Row(children: [
          for (final (v, t) in const [('dots', 'Live dots'), ('lock', 'Lock photo'), ('picture', 'Picture')]) ...[
            Expanded(child: _chip(t, on: wall == v, onTap: () => tetrisHomeWallpaper.save(ref, v))),
            if (v != 'picture') const SizedBox(width: 6),
          ],
        ]),
        const SizedBox(height: 6),
        Row(children: [
          Expanded(
              child: _chip('Choose a picture',
                  onTap: () => ref.read(denialBridgeProvider).launchApplication(['denial-settings', 'wallpapers']))),
          const SizedBox(width: 6),
          Expanded(child: _chip('From Gallery', onTap: () => ref.read(denialBridgeProvider).launchApplication(['tetris-gallery']))),
        ]),
        _title('Widgets under the clock'),
        for (final (i, k) in widgets.indexed)
          Padding(
            padding: const EdgeInsets.only(bottom: 6),
            child: Row(children: [
              Expanded(
                  child: Text(_widgetNames[k]!, style: const TextStyle(color: _white, fontSize: 15, fontWeight: FontWeight.w500))),
              _chip('↑', onTap: i > 0 ? () => move(i, -1) : null, height: 36),
              const SizedBox(width: 6),
              _chip('↓', onTap: i < widgets.length - 1 ? () => move(i, 1) : null, height: 36),
              const SizedBox(width: 6),
              _chip('×', onTap: () => _saveHomeWidgets(ref, [...widgets]..removeAt(i)), height: 36),
            ]),
          ),
        if (widgets.isEmpty)
          const Padding(
            padding: EdgeInsets.only(bottom: 6),
            child: Text('None', style: TextStyle(color: Color(0x80FFFFFF), fontSize: 14)),
          ),
        if (missing.isNotEmpty)
          Wrap(spacing: 6, runSpacing: 6, children: [
            for (final k in missing)
              IntrinsicWidth(child: _chip('+ ${_widgetNames[k]}', onTap: () => _saveHomeWidgets(ref, [...widgets, k]), height: 36)),
          ]),
        const SizedBox(height: 10),
        Row(children: [
          Expanded(
              child: _chip('More home settings',
                  onTap: () => ref.read(denialBridgeProvider).launchApplication(['denial-settings', 'plugins']))),
          const SizedBox(width: 6),
          Expanded(child: _chip('Close', onTap: () => setState(() => _open = false))),
        ]),
      ],
    );
  }
}


/// Counts the app drawer's openings; the drawer (fork.py) adds one each time it comes on screen.
final tetrisDrawerOpens = ValueNotifier(0);

/// A drawer tile whose icon builds itself from the icon grid's dots each time the drawer opens
/// (Style (CMF) > Icons build from dots): every dot grows from nothing in a scattered wave down the screen,
/// until the dots overlap and the icon is whole; the name comes in after it.
class TetrisDotBuild extends ConsumerStatefulWidget {
  const TetrisDotBuild({super.key, required this.icon, required this.child});

  /// The icon's square in the tile.
  final Rect Function(Size tile) icon;
  final Widget child;

  @override
  ConsumerState<TetrisDotBuild> createState() => _TetrisDotBuildState();
}

class _TetrisDotBuildState extends ConsumerState<TetrisDotBuild> with SingleTickerProviderStateMixin {
  late final _t = AnimationController(vsync: this, duration: const Duration(milliseconds: 900), value: 1);
  double _delay = 0;

  // A tile's own build takes this share of the animation; the rest is the wave's delay down the screen.
  static const _own = 0.72;
  static const _frames = 32;

  // The dot masks, drawn once and shared by every tile (all tiles are one size): a clip of hundreds of
  // circles on every tile and frame made the drawer stutter (about 12 frames a second).
  static List<ui.Image>? _masks;
  static String? _maskKey;
  static double _maskScale = 1;

  // icons.py's dot grids on a 256 px icon: cell, first pixel, cells across, dot radius.
  static const _grids = {'bold': (11.0, 34.0, 17, 3.6), 'fine': (8.0, 36.0, 23, 2.6)};

  /// Each frame: the icon's tile fading in, and on it the icon's own dots (icons.py's grid, so each one is
  /// whole) popping in, scattered, top rows first; the name fades in after.
  void _makeMasks(Size size, double scale, String grid) {
    final key = '$size $scale $grid';
    if (_maskKey == key && _masks != null) return;
    for (final m in _masks ?? const <ui.Image>[]) {
      m.dispose();
    }
    final r = Offset.zero & size; // the icon's own box
    final px = r.width / 256;
    final (cell, first, n, radius) = _grids[grid] ?? _grids['bold']!;
    final tile = RRect.fromRectAndRadius(r.deflate(8 * px), Radius.circular(60 * px));
    _masks = [
      for (var k = 0; k < _frames; k++)
        () {
          final u = k / (_frames - 1) * _own; // this tile's time
          final recorder = ui.PictureRecorder();
          final canvas = Canvas(recorder)..scale(scale);
          final fade = (u / 0.3).clamp(0.0, 1.0);
          canvas.drawRRect(tile, Paint()..color = Color.fromRGBO(255, 255, 255, Curves.easeOut.transform(fade)));
          final dot = Paint()..color = const Color(0xFFFFFFFF);
          for (var cy = 0; cy < n; cy++) {
            for (var cx = 0; cx < n; cx++) {
              final noise = ((cx * 73856093) ^ (cy * 19349663)) % 1000 / 1000;
              final p = ((u - 0.08 - noise * 0.3 - cy / n * 0.14) / 0.2).clamp(0.0, 1.0);
              if (p == 0) continue;
              canvas.drawCircle(Offset(r.left + (first + (cx + 0.5) * cell) * px, r.top + (first + (cy + 0.5) * cell) * px),
                  (radius + 1) * px * Curves.easeOutBack.transform(p), dot);
            }
          }
          return recorder.endRecording().toImageSync((size.width * scale).ceil(), (size.height * scale).ceil());
        }(),
    ];
    _maskKey = key;
    _maskScale = scale;
  }

  void _start() {
    if (!mounted || !tetrisDrawerBuild.read(ref.read(shellSettingsProvider))) return;
    final box = context.findRenderObject();
    if (box is! RenderBox || !box.hasSize) return;
    _makeMasks(widget.icon(box.size).size, MediaQuery.devicePixelRatioOf(context), tetrisDotIconGrid.read(ref.read(shellSettingsProvider)));
    final screen = MediaQuery.sizeOf(context);
    final at = box.localToGlobal(Offset.zero);
    _delay = screen.height > 0
        ? (at.dy / screen.height).clamp(0.0, 1.0) * 0.25 + (at.dx / screen.width).clamp(0.0, 1.0) * 0.05
        : 0;
    _t.forward(from: 0);
  }

  @override
  void initState() {
    super.initState();
    tetrisDrawerOpens.addListener(_start);
    WidgetsBinding.instance.addPostFrameCallback((_) => _start());
  }

  @override
  void dispose() {
    tetrisDrawerOpens.removeListener(_start);
    _t.dispose();
    super.dispose();
  }

  /// [icon] with this tile's dot mask at the animation's current point.
  Widget masked(Widget icon) {
    final u = _t.value - _delay;
    final masks = _masks;
    if (_t.isCompleted || u >= _own || masks == null) return icon;
    if (u <= 0) return Opacity(opacity: 0, child: icon);
    final mask = masks[(u / _own * (_frames - 1)).round()];
    return ShaderMask(
      blendMode: BlendMode.dstIn,
      shaderCallback: (b) => ImageShader(
        mask,
        TileMode.decal,
        TileMode.decal,
        (Matrix4.translationValues(b.left, b.top, 0)..multiply(Matrix4.diagonal3Values(1 / _maskScale, 1 / _maskScale, 1))).storage,
      ),
      child: icon,
    );
  }

  // The icon under it (TetrisIconTint) puts the mask on: inside the tint, as a colour filter inside a mask layer
  // was dropped for some icons.
  @override
  Widget build(BuildContext context) => _DotBuildScope(state: this, child: widget.child);
}

class _DotBuildScope extends InheritedWidget {
  const _DotBuildScope({required this.state, required super.child});

  final _TetrisDotBuildState state;

  @override
  bool updateShouldNotify(_DotBuildScope old) => old.state != state;

}

/// The torch: the rear flash LED, through tetris-torch's socket (a root helper; the chip is on
/// I2C). Null while the helper can't be reached, which leaves the tile greyed out.
final _torchProvider = NotifierProvider<_Torch, bool?>(_Torch.new);

class _Torch extends Notifier<bool?> {
  @override
  bool? build() {
    unawaited(_ask('state'));
    ref.listen(shellSettingsProvider.select(tetrisTorchLevel.read), (_, _) {
      if (state == true) unawaited(_ask(_on()));
    });
    return false;
  }

  String _on() => 'on ${tetrisTorchLevel.read(ref.read(shellSettingsProvider)).round()}';

  Future<void> _ask(String word) async {
    try {
      final socket = await Socket.connect(
        InternetAddress('/run/tetris-torch.sock', type: InternetAddressType.unix),
        0,
        timeout: const Duration(seconds: 2),
      );
      socket.write('$word\n');
      await socket.flush();
      final reply = await utf8.decoder.bind(socket).join().timeout(const Duration(seconds: 3));
      socket.destroy();
      state = reply.trim() == 'on';
    } catch (_) {
      state = null;
    }
  }

  void toggle() => unawaited(_ask(state == true ? 'off' : _on()));
}

final class TetrisTorchTile implements ShellQuickTile {
  const TetrisTorchTile();

  @override
  String get id => 'tetris_lock.torch';

  @override
  QuickTileState? watch(BuildContext context, WidgetRef ref) {
    final on = ref.watch(_torchProvider);
    return QuickTileState(
      icon: on == true ? Icons.flashlight_on_rounded : Icons.flashlight_off_rounded,
      title: 'Torch',
      subtitle: on == null ? 'Unavailable' : (on ? 'On' : 'Off'),
      active: on == true,
      enabled: on != null,
    );
  }

  @override
  void activate(WidgetRef ref) => ref.read(_torchProvider.notifier).toggle();
}

/// Quick settings tile for Settings → Power (CMF) → Low power mode.
final class TetrisPowerTile implements ShellQuickTile {
  const TetrisPowerTile();

  @override
  String get id => 'tetris_power.tile';

  @override
  QuickTileState? watch(BuildContext context, WidgetRef ref) {
    final on = tetrisPowerOn.watch(ref);
    final auto = tetrisPowerAuto.watch(ref);
    return QuickTileState(
      icon: on ? Icons.battery_saver_rounded : Icons.battery_std_rounded,
      title: 'Low power',
      subtitle: on ? 'On' : (auto == 'off' ? 'Off' : 'Auto at $auto %'),
      active: on,
      enabled: true,
    );
  }

  @override
  void activate(WidgetRef ref) => tetrisPowerOn.save(ref, !tetrisPowerOn.read(ref.read(shellSettingsProvider)));
}

/// Quick settings tile for one of Settings → Privacy (CMF)'s switches; it flips the same option.
final class TetrisPrivacyTile implements ShellQuickTile {
  const TetrisPrivacyTile(this.kind, this.label, this.onIcon, this.offIcon);

  final String kind;
  final String label;
  final IconData onIcon;
  final IconData offIcon;

  @override
  String get id => 'tetris_privacy.tile.$kind';

  @override
  QuickTileState? watch(BuildContext context, WidgetRef ref) {
    if (!tetrisPrivacyTiles.watch(ref)) return null;
    final s = ref.watch(tetrisPrivacyProvider)?.state[kind] ?? '';
    return QuickTileState(
      icon: s == 'off' ? offIcon : onIcon,
      title: label,
      subtitle: switch (s) {
        'on' => 'On',
        'off' => 'Off',
        'busy' => 'Switching',
        'error' => 'Failed',
        _ => 'Unavailable',
      },
      active: s == 'on',
      enabled: s != '' && s != 'busy',
      busy: s == 'busy',
    );
  }

  @override
  void activate(WidgetRef ref) {
    final o = _privacyOptions[kind]!;
    o.save(ref, !o.read(ref.read(shellSettingsProvider)));
  }
}

const tetrisPrivacyTilesList = [
  TetrisPrivacyTile('camera', 'Camera', Icons.videocam_rounded, Icons.videocam_off_rounded),
  TetrisPrivacyTile('microphone', 'Microphone', Icons.mic_rounded, Icons.mic_off_rounded),
  TetrisPrivacyTile('location', 'Location', Icons.location_on_rounded, Icons.location_off_rounded),
];

/// Quick settings tile for Settings → Hotspot (CMF): flips the same switch; shows how many devices joined.
final class TetrisHotspotTile implements ShellQuickTile {
  const TetrisHotspotTile();

  @override
  String get id => 'tetris_hotspot.tile';

  @override
  QuickTileState? watch(BuildContext context, WidgetRef ref) {
    final h = ref.watch(tetrisHotspotProvider);
    final p = ref.watch(tetrisPrivacyProvider)?.state;
    final s = h?.state;
    final n = h?.devices ?? 0;
    final off = p?['wifi'] == 'off';
    return QuickTileState(
      icon: s == 'on' ? Icons.wifi_tethering_rounded : Icons.wifi_tethering_off_rounded,
      title: 'Hotspot',
      subtitle: switch (s) {
        'on' => n == 1 ? '1 device' : '$n devices',
        'busy' => 'Switching',
        _ when p?['wifi'] == 'off' => 'Wi-Fi off',
        _ when p?['cellular'] == 'off' => 'No mobile data',
        'error' => 'Failed',
        null => 'Unavailable',
        _ => 'Off',
      },
      active: s == 'on',
      enabled: s != null && s != 'busy' && (s == 'on' || !off),
      busy: s == 'busy',
    );
  }

  @override
  void activate(WidgetRef ref) =>
      tetrisHotspotOn.save(ref, !tetrisHotspotOn.read(ref.read(shellSettingsProvider)));
}
