// The CMF lock screen: a dot-matrix face for the phone's lock screen, with its own lock, battery
// and charging glyphs, and its page in Settings → Plugins. tools/install-keyboard.sh copies it
// into tetris_desktop and fork.py puts it where Denial's lock screen draws its clock block, so
// Denial's depth effect (the wallpaper's subject over the time) works with it as with its own.
// Values live in Denial's settings document under "plugins", like the keyboard's.
import 'dart:math' as math;

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:denial_clock_ui/clock_face.dart' show HomeClockPart;
import 'package:denial_flutter_sdk/applications.dart' show HomeClockInfo;
import 'package:denial_flutter_sdk/localization.dart' show isTwentyFourHourClock;
import 'package:denial_flutter_sdk/plugin_settings.dart';
import 'package:denial_flutter_sdk/system_services.dart' show mediaPlaybackProvider, mediaPlayerServiceProvider;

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

/// App icons (devices/tetris/rice/icons.py reads it) and the status bar's glyphs as dots.
const tetrisDotIcons = SwitchOption('tetris_icons.dots', initial: true);
const tetrisDotIconGrid = ChoiceOption('tetris_icons.grid', initial: 'bold');

/// The status bar's time and battery percentage and the shade's clock and date in the 5×7 dots.
const tetrisDotText = SwitchOption('tetris_style.dot_text', initial: true);

/// The status bar's distance from the screen's sides; the CMF Phone 1's rounded corners clip Denial's 20.
const tetrisStatusInset = SliderOption('tetris_style.status_inset', initial: 34, min: 12, max: 60, step: 2, unit: ' px');

const _accents = {
  'orange': Color(0xFFFF6A13),
  'white': Color(0xFFFFFFFF),
};
const _white = Color(0xFFFFFFFF);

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
      label: 'Time',
      description: 'Hours over minutes, or on one line',
      choices: {'stacked': 'Stacked', 'line': 'One line'},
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
  ];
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
      label: 'Time',
      description: 'On one line, or hours over minutes',
      choices: {'line': 'One line', 'stacked': 'Stacked'},
    ),
    SettingsRow(
      tetrisHomeAlign,
      label: 'Position',
      description: 'Where the time, date and battery sit in the clock\'s tile',
      choices: {'center': 'Centred', 'left': 'Left'},
    ),
    SettingsRow(tetrisHomeGrid, label: 'Unlit dots', description: 'The whole matrix faintly'),
    SettingsRow(tetrisHomeSize, label: 'Size', description: 'Of the time'),
    SettingsRow(tetrisHomeWeather, label: 'Weather', description: 'Temperature and sky under the date, in dots'),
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
    centered: tetrisHomeAlign.watch(ref) != 'left',
    accent: _accents[tetrisLockAccent.watch(ref)] ?? _accents['orange']!,
    grid: tetrisHomeGrid.watch(ref),
    size: tetrisHomeSize.watch(ref) / 100,
    widthShare: 0.6,
    middle: true,
  );
  final weather = tetrisHomeWeather.watch(ref) ? _weatherLine(clock) : null;
  final media = tetrisHomeMedia.watch(ref);
  if (weather == null && !media) return face;
  final accent = _accents[tetrisLockAccent.watch(ref)] ?? _accents['orange']!;
  return Column(
    children: [
      Expanded(child: face),
      if (weather != null) TetrisDotLine(weather, color: const Color(0xCCFFFFFF)),
      if (media) _TetrisNowPlaying(accent: accent),
    ],
  );
}

String? _weatherLine(HomeClockInfo clock) {
  final w = clock.weather;
  if (!w.available || w.displayTemperature == null) return null;
  final sky = switch (w.condition.name) {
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
  return '${w.displayTemperature}° $sky'.trim();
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
    var t = text.toUpperCase().split('').map((c) => _font.containsKey(c) ? c : ' ').join();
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
  const _TetrisNowPlaying({required this.accent});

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
    centered: tetrisLockAlign.watch(ref) != 'left',
    accent: _accents[tetrisLockAccent.watch(ref)] ?? _accents['orange']!,
    grid: tetrisLockGrid.watch(ref),
    size: tetrisLockSize.watch(ref) / 100,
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
  });

  /// Centred in the block's height too (the home tile), not hung from its top (the lock screen).
  final bool middle;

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
    final time = stacked ? [_text(hours), _text(minutes)] : [_text('$hours:$minutes')];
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
        final rows = time.length * 7 + (time.length - 1);
        final small = (box.maxWidth / 90).clamp(2.5, 4.0);
        final details = small * 7 * 2 + small * 6;
        final pitch = math.min(box.maxWidth * widthShare / cols, (box.maxHeight - details) / rows) * size;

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
            dots(_battery(capacity), small, low ? accent : _white),
            SizedBox(width: small * 2),
            if (capacity != null) dots(_text('$capacity%'), small, _white),
            if (charging) ...[SizedBox(width: small * 2), dots(_bolt, small, accent)],
          ],
        );
        return Padding(
          padding: EdgeInsets.symmetric(horizontal: small * 2),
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
                      dots(line, pitch, _white, off: unlit),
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
            ],
          ),
        );
      },
    ));
  }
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
