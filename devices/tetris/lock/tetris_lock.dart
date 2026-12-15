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

const tetrisLockFace = SwitchOption('tetris_lock.face', initial: true);
const tetrisLockLayout = ChoiceOption('tetris_lock.layout', initial: 'stacked');
const tetrisLockAccent = ChoiceOption('tetris_lock.accent', initial: 'orange');
const tetrisLockGrid = SwitchOption('tetris_lock.grid', initial: true);
const tetrisLockSize = SliderOption('tetris_lock.size', initial: 100, min: 60, max: 100, step: 5, unit: ' %');

const _accents = {
  'orange': Color(0xFFFF6A13),
  'red': Color(0xFFE5202E),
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
      tetrisLockAccent,
      label: 'Accent',
      description: 'The date mark, charging and a low battery',
      choices: {'orange': 'Orange', 'red': 'Red', 'white': 'White'},
    ),
    SettingsRow(tetrisLockGrid, label: 'Unlit dots', description: 'The whole matrix faintly, as on a real panel'),
    SettingsRow(tetrisLockSize, label: 'Size', description: 'Of the time'),
  ];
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
    required this.accent,
    required this.grid,
    required this.size,
  });

  final HomeClockInfo clock;
  final Set<HomeClockPart> parts;
  final bool showStatus;
  final bool stacked;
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
    final unlit = grid ? const Color(0x1FFFFFFF) : null;

    // Rows centre on their own, so every layer (time, date, status) lines up whatever it holds.
    return Align(
      alignment: Alignment.topCenter,
      child: LayoutBuilder(
      builder: (context, box) {
        // The time takes the block's width, or its height less the details, whichever is tighter.
        final cols = time.map((line) => line.first.length).reduce(math.max);
        final rows = time.length * 7 + (time.length - 1);
        final small = (box.maxWidth / 90).clamp(2.5, 4.0);
        final details = small * 7 * 2 + small * 5;
        final pitch = math.min(box.maxWidth / cols, (box.maxHeight - details) / rows) * size;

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
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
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
            SizedBox(height: small * 3),
            part(
              HomeClockPart.time,
              Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  for (final (i, line) in time.indexed) ...[
                    if (i > 0) SizedBox(height: pitch),
                    dots(line, pitch, _white, off: unlit),
                  ],
                ],
              ),
            ),
          ],
        );
      },
    ));
  }
}

/// Paints [glyph] ('#' lit, anything else unlit) as round dots [pitch] apart.
class _DotPainter extends CustomPainter {
  _DotPainter(this.glyph, {required this.pitch, required this.lit, this.unlit});

  final List<String> glyph;
  final double pitch;
  final Color lit;
  final Color? unlit;

  @override
  void paint(Canvas canvas, Size size) {
    final on = Paint()..color = lit;
    final off = unlit == null ? null : (Paint()..color = unlit!);
    final r = pitch * 0.38;
    for (var y = 0; y < glyph.length; y++) {
      final row = glyph[y];
      for (var x = 0; x < row.length; x++) {
        final paint = row[x] == '#' ? on : off;
        if (paint != null) canvas.drawCircle(Offset((x + 0.5) * pitch, (y + 0.5) * pitch), r, paint);
      }
    }
  }

  @override
  bool shouldRepaint(_DotPainter old) =>
      old.pitch != pitch || old.lit != lit || old.unlit != unlit || !_same(old.glyph, glyph);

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
