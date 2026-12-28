// Our own keyboard for the CMF Phone 1 (tetris), in place of Denial's stock panel: German QWERTZ
// with ü ö ä and a number row, big keys, accents on a long press, a page of terminal keys (Esc,
// Tab, Ctrl, Alt, arrows) and suggestions from Denial's dictionaries. tools/install-keyboard.sh
// puts it into a copy of Denial's reference desktop; it types through the same ShellOskKeyIntents
// as the stock panel. One painter draws every key, so a touch repaints one canvas and rebuilds
// no widgets. Its options are a page of their own in Settings → Plugins.
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:denial_flutter_sdk/platform.dart';
import 'package:denial_flutter_sdk/plugin_settings.dart';

import '../../state/reference_shell_metrics.dart';
import 'shell_osk_panel.dart'
    show ShellOskKeyIntent, ShellOskPresentation, ShellOskWordRequest;

const _bg = Color(0xFF0B0B0C);
const _keyFill = Color(0xFF1C1C1F);
const _modFill = Color(0xFF2A2A2F);
const _downFill = Color(0xFF3D3D44);
const _ink = Color(0xFFF2F2F2);
const _dim = Color(0xFF8D8A85);
const _accent = Color(0xFFFF6A1A);
const _accentDown = Color(0xFFFF8A4A);
const _font = 'Maerz';

// ---- Settings ------------------------------------------------------------------------------

/// The keys' share of the screen's height, in %, upright and on its side.
const tetrisKeyboardHeight = SliderOption(
  'tetris_keyboard.height',
  initial: 33,
  min: 24,
  max: 45,
  step: 1,
  unit: ' %',
);
const tetrisKeyboardHeightLandscape = SliderOption(
  'tetris_keyboard.heightLandscape',
  initial: 40,
  min: 30,
  max: 55,
  step: 1,
  unit: ' %',
);
const tetrisKeyboardNumberRow = SwitchOption('tetris_keyboard.numberRow', initial: true);
const tetrisKeyboardClipboard = SwitchOption('tetris_keyboard.clipboard', initial: true);
const tetrisKeyboardTerminalRow = SwitchOption('tetris_keyboard.terminalRow', initial: true);

final class TetrisKeyboardSettings implements ShellSettingsPage {
  const TetrisKeyboardSettings();

  @override
  String get id => 'tetris_keyboard.settings';

  @override
  String title(BuildContext context) => 'Keyboard (CMF Phone 1)';

  @override
  List<SettingsRow> rows(BuildContext context) => const [
    SettingsRow(
      tetrisKeyboardHeight,
      label: 'Height',
      description: 'How much of the screen the keys take, phone upright',
    ),
    SettingsRow(
      tetrisKeyboardHeightLandscape,
      label: 'Height on its side',
      description: 'How much of the screen the keys take in landscape',
    ),
    SettingsRow(tetrisKeyboardNumberRow, label: 'Number row', description: 'Digits above the letters'),
    SettingsRow(
      tetrisKeyboardClipboard,
      label: 'Copy and paste',
      description: 'Select all, Copy and Paste on the suggestion strip while no word is typed. '
          'In kitty: Copy output (the last command\'s) and Paste',
    ),
    SettingsRow(
      tetrisKeyboardTerminalRow,
      label: 'Terminal keys',
      description: 'In kitty, a row with Esc, Tab, Ctrl, Alt, ~ | / - and the arrows above the keys',
    ),
  ];
}

/// The chosen heights, put where the shell's metrics read them. The keyboard layer watches them,
/// so a new height lays the panel out again.
(double, double) tetrisKeyboardShares(WidgetRef ref) {
  final shares = (tetrisKeyboardHeight.watch(ref) / 100, tetrisKeyboardHeightLandscape.watch(ref) / 100);
  ReferenceShellMetrics.oskShares = shares;
  return shares;
}

/// Terminals copy and paste with Ctrl+Shift; Ctrl+C there interrupts.
const _terminals = {'kitty'};

bool _terminal(TetrisKeyboard keyboard) =>
    keyboard.terminalRow && _terminals.contains(keyboard.appId);

enum _Kind { char, shift, backspace, space, enter, layer, key, ctrl, alt }

enum _Layer { letters, symbols, more, numbers }

enum _Shift { off, once, locked }

class _Key {
  const _Key(this.kind, this.label, [this.value = '', this.width = 1.0]);
  final _Kind kind;
  final String label;

  /// The character, the X keysym, or the layer it opens.
  final String value;

  /// In letter keys; a row holds 11.
  final double width;
}

_Key _c(String c, [double width = 1.0]) => _Key(_Kind.char, c, c, width);
List<_Key> _chars(String row) => [for (final c in row.split(' ')) _c(c)];
_Key _k(String label, String keysym, [double width = 11 / 8]) =>
    _Key(_Kind.key, label, keysym, width);

const _shiftKey = _Key(_Kind.shift, '', '', 2);
const _backKey = _Key(_Kind.backspace, '', '', 2);
const _numberRow = '1 2 3 4 5 6 7 8 9 0';

/// Above the letters and symbols while a terminal is in front: 12 keys in the 11 of a row.
final _terminalRow = [
  _k('Esc', 'Escape', 11 / 12),
  _k('Tab', 'Tab', 11 / 12),
  const _Key(_Kind.ctrl, 'Ctrl', '', 11 / 12),
  const _Key(_Kind.alt, 'Alt', '', 11 / 12),
  for (final c in const ['~', '|', '/', '-']) _c(c, 11 / 12),
  _k('←', 'Left', 11 / 12),
  _k('↓', 'Down', 11 / 12),
  _k('↑', 'Up', 11 / 12),
  _k('→', 'Right', 11 / 12),
];

List<_Key> _bottom(String label, _Layer to) => [
  _Key(_Kind.layer, label, to.name, 1.6),
  _c(','),
  const _Key(_Kind.space, '', ' ', 5.2),
  _c('.'),
  const _Key(_Kind.enter, '', '', 2.2),
];

final _rows = <_Layer, List<List<_Key>>>{
  _Layer.letters: [
    _chars(_numberRow),
    _chars('q w e r t z u i o p ü'),
    _chars('a s d f g h j k l ö ä'),
    [_shiftKey, ..._chars('y x c v b n m'), _backKey],
    _bottom('?123', _Layer.symbols),
  ],
  _Layer.symbols: [
    _chars(_numberRow),
    _chars('@ # € \$ % & - + ( ) /'),
    _chars('* " \' : ; ! ? _ = ~ \\'),
    [
      const _Key(_Kind.layer, 'Esc …', 'more', 2),
      ..._chars('< > [ ] { } |'),
      _backKey,
    ],
    _bottom('ABC', _Layer.letters),
  ],
  _Layer.more: [
    [
      _k('Esc', 'Escape'),
      _k('Tab', 'Tab'),
      const _Key(_Kind.ctrl, 'Ctrl', '', 11 / 8),
      const _Key(_Kind.alt, 'Alt', '', 11 / 8),
      _k('←', 'Left'),
      _k('↓', 'Down'),
      _k('↑', 'Up'),
      _k('→', 'Right'),
    ],
    _chars('^ ° § £ ¥ ` ´ ¿ ¡ « »'),
    _chars('„ “ ” ‚ ‘ ’ … – — • ×'),
    [
      const _Key(_Kind.layer, '?123', 'symbols', 2),
      _k('Home', 'Home', 1.4),
      _k('End', 'End', 1.4),
      _k('PgUp', 'PageUp', 1.4),
      _k('PgDn', 'PageDown', 1.4),
      _k('Del', 'Delete', 1.4),
      _backKey,
    ],
    _bottom('ABC', _Layer.letters),
  ],
  _Layer.numbers: [
    [_c('1', 2.75), _c('2', 2.75), _c('3', 2.75), _c('-', 2.75)],
    [_c('4', 2.75), _c('5', 2.75), _c('6', 2.75), _c(',', 2.75)],
    [_c('7', 2.75), _c('8', 2.75), _c('9', 2.75), const _Key(_Kind.backspace, '', '', 2.75)],
    [
      const _Key(_Kind.layer, 'ABC', 'letters', 2.75),
      _c('0', 2.75),
      _c('.', 2.75),
      const _Key(_Kind.enter, '', '', 2.75),
    ],
  ],
};

/// What a long press offers, for the key's lower-case character.
const _accents = <String, List<String>>{
  'a': ['ä', 'à', 'á', 'â', 'æ', 'ã', 'å'],
  'e': ['é', 'è', 'ê', 'ë', '€'],
  'i': ['í', 'ì', 'î', 'ï'],
  'o': ['ö', 'ó', 'ò', 'ô', 'õ', 'ø', 'œ'],
  'u': ['ü', 'ú', 'ù', 'û'],
  's': ['ß', 'š', 'ś'],
  'c': ['ç', 'č', 'ć'],
  'n': ['ñ', 'ń'],
  'y': ['ý', 'ÿ'],
  'z': ['ž', 'ź', 'ż'],
  'l': ['ł'],
  '.': ['?', '!', ':', ';', '…'],
  ',': ['\'', '"', '-', '@'],
  '-': ['–', '—', '_', '+'],
  '0': ['°', '+'],
  '1': ['¹', '½', '¼'],
  '2': ['²'],
  '3': ['³', '¾'],
  '€': ['\$', '£', '¥', '¢'],
  '?': ['¿'],
  '!': ['¡'],
};

final _wordChar = RegExp(r"^[\p{L}\p{M}'’]$", unicode: true);
final _sentenceEnd = RegExp(r'[.!?]\s+$');

// Text-input content hints and purposes (zwp_text_input_v3).
const _hintAutoCapitals = 0x4;
const _hintLowercase = 0x8;
const _hintUppercase = 0x10;
const _hintTitlecase = 0x20;
const _hintHidden = 0x40;
const _hintSensitive = 0x80;
const _hintLatin = 0x100;
const _hintMultiline = 0x200;
const _purposeNormal = 0;
const _purposeAlpha = 1;
const _purposeName = 7;
const _numericPurposes = {2, 3, 4, 9};

class TetrisKeyboard extends StatefulWidget {
  const TetrisKeyboard({
    super.key,
    this.presentation = ShellOskPresentation.sheet,
    this.onKey,
    this.onKeyDown,
    this.showKeyPopup = true,
    this.textInputState,
    this.textInputStates,
    this.predictions,
    this.onPredict,
    this.onStripDragStart,
    this.onStripDragUpdate,
    this.onStripDragEnd,
    this.onStripDragCancel,
    this.numberRow = true,
    this.clipboard = true,
    this.appId,
    this.terminalRow = true,
  });

  final ShellOskPresentation presentation;
  final ValueChanged<ShellOskKeyIntent>? onKey;

  /// A key went down: the host's haptic tick.
  final VoidCallback? onKeyDown;
  final bool showKeyPopup;
  final DenialTextInputState? textInputState;
  final Stream<DenialTextInputState>? textInputStates;
  final Stream<DenialTextPrediction>? predictions;
  final ValueChanged<ShellOskWordRequest>? onPredict;

  /// Dragging the suggestion strip moves the sheet, as on the stock panel.
  final VoidCallback? onStripDragStart;
  final ValueChanged<double>? onStripDragUpdate;
  final ValueChanged<double>? onStripDragEnd;
  final VoidCallback? onStripDragCancel;

  /// The digits above the letters and symbols.
  final bool numberRow;

  /// Select all, Copy and Paste on the strip while it has no suggestions.
  final bool clipboard;

  /// The app in front, which the keys go to.
  final String? appId;

  /// The terminal keys above the rest while a terminal is in front.
  final bool terminalRow;

  @override
  State<TetrisKeyboard> createState() => _TetrisKeyboardState();
}

class _Placed {
  _Placed(this.key, this.rect, this.hit);
  final _Key key;
  final Rect rect;
  final Rect hit;
}

class _Press {
  _Press(this.placed, this.at) : anchor = at.dx;
  _Placed placed;
  Offset at;

  /// Where the space bar last moved the cursor from.
  double anchor;
  Timer? timer;

  /// Shown after a long press, and the one the finger is on.
  List<String>? alts;
  int pick = 0;

  /// Typed already (by a later key going down, or the space bar moving the cursor).
  bool done = false;
}

class _TetrisKeyboardState extends State<TetrisKeyboard> {
  _Layer _layer = _Layer.letters;
  _Shift _shift = _Shift.off;
  bool _shiftAuto = false;
  int _lastShiftTap = -1000;
  bool _ctrl = false;
  bool _alt = false;

  final _presses = <int, _Press>{};
  final _repaint = ValueNotifier<int>(0);
  final _clock = Stopwatch()..start();
  Timer? _repeat;

  List<List<_Placed>> _placed = const [];
  Size _size = Size.zero;
  _Layer? _placedLayer;
  double _unit = 1;
  double _rowHeight = 1;
  final _labels = <String, TextPainter>{};

  /// The word before the cursor as far as we know it, and where each letter was touched.
  String _word = '';
  final _touches = <Offset>[];
  bool _manualCapital = false;
  int _serial = 0;
  String? _correction;

  /// The letters that continue a predicted word: their keys reach a little into their
  /// neighbours' (see [_at]). Only for [_nextFor], the word they were predicted for.
  Set<String> _next = const {};
  String? _nextFor;
  final _strip = ValueNotifier<List<String>>(const []);
  /// The strip's Copy/Paste chip just tapped, shown done for a moment: the chord itself shows nothing.
  final _done = ValueNotifier<String?>(null);
  Timer? _doneTimer;

  /// The last characters before the cursor, for automatic capitals.
  String _tail = '';
  int _lastEdit = -1000;

  DenialTextInputState? _input;
  StreamSubscription<DenialTextInputState>? _inputs;
  StreamSubscription<DenialTextPrediction>? _predictions;

  @override
  void initState() {
    super.initState();
    _input = widget.textInputState;
    _subscribe();
    _beginEditor();
  }

  @override
  void didUpdateWidget(TetrisKeyboard old) {
    super.didUpdateWidget(old);
    if (old.numberRow != widget.numberRow || _terminal(old) != _terminal(widget)) _placedLayer = null;
    if (old.textInputStates != widget.textInputStates || old.predictions != widget.predictions) {
      _unsubscribe();
      _subscribe();
    }
  }

  @override
  void dispose() {
    _unsubscribe();
    _repeat?.cancel();
    for (final press in _presses.values) {
      press.timer?.cancel();
    }
    _repaint.dispose();
    _strip.dispose();
    _doneTimer?.cancel();
    _done.dispose();
    for (final label in _labels.values) {
      label.dispose();
    }
    super.dispose();
  }

  void _subscribe() {
    _inputs = widget.textInputStates?.listen(_onInput);
    _predictions = widget.predictions?.listen(_onPrediction);
  }

  void _unsubscribe() {
    _inputs?.cancel();
    _predictions?.cancel();
  }

  void _redraw() => _repaint.value++;

  // ---- The editor ------------------------------------------------------------------------

  void _onInput(DenialTextInputState input) {
    final before = _input;
    _input = input;
    if (before == null ||
        input.activationSerial != before.activationSerial ||
        input.active != before.active ||
        input.contentPurpose != before.contentPurpose ||
        input.contentHint != before.contentHint) {
      _beginEditor();
      return;
    }
    // The editor's own text, once it has caught up with what we typed.
    final text = input.textBeforeCursor;
    if (text != null && _clock.elapsedMilliseconds - _lastEdit > 400) {
      _tail = _last(text);
      final word = _trailingWord(text);
      if (word != _word) {
        _word = word;
        _touches.clear();
        _manualCapital = false;
        _predict();
      }
      _autoShift();
      _redraw();
    }
  }

  void _beginEditor() {
    final input = _input;
    final active = input != null && input.active;
    _endWord();
    _ctrl = _alt = false;
    _tail = _last(input?.textBeforeCursor ?? '');
    final layer = active && _numericPurposes.contains(input.contentPurpose)
        ? _Layer.numbers
        : _Layer.letters;
    _shift = active && input.contentHint & _hintUppercase != 0 ? _Shift.locked : _Shift.off;
    _shiftAuto = false;
    _autoShift();
    if (layer != _layer) {
      _layer = layer;
      // Laid out already: lay out again for the new keys.
      if (_placedLayer != null) setState(() {});
    }
    _redraw();
  }

  static String _last(String text) => text.length > 8 ? text.substring(text.length - 8) : text;

  static String _trailingWord(String text) {
    var i = text.length;
    while (i > 0 && _wordChar.hasMatch(text[i - 1])) {
      i--;
    }
    return text.substring(i);
  }

  /// Automatic capitals: none, at a sentence's start, or at every word's (names, titles).
  int get _capitals {
    final input = _input;
    if (input == null || !input.active || input.inputMethod) return 0;
    final hint = input.contentHint;
    if (hint & (_hintLowercase | _hintHidden | _hintSensitive) != 0) return 0;
    if (hint & _hintTitlecase != 0 || input.contentPurpose == _purposeName) return 2;
    if (hint & _hintAutoCapitals != 0) return 1;
    // An editor that states other hints without capitals does not want them.
    if (hint & ~(_hintMultiline | _hintLatin) != 0 || input.legacy) return 0;
    return input.contentPurpose == _purposeNormal || input.contentPurpose == _purposeAlpha
        ? 1
        : 0;
  }

  bool get _predicts {
    final input = _input;
    return input != null &&
        input.active &&
        !input.inputMethod &&
        input.contentHint & (_hintHidden | _hintSensitive) == 0 &&
        const {_purposeNormal, _purposeAlpha, _purposeName}.contains(input.contentPurpose);
  }

  void _autoShift() {
    if (_shift == _Shift.locked) return;
    final capitals = _capitals;
    final atStart = capitals == 2
        ? _tail.isEmpty || _tail.endsWith(' ') || _tail.endsWith('\n')
        : capitals == 1 &&
              (_tail.trim().isEmpty || _tail.endsWith('\n') || _sentenceEnd.hasMatch(_tail));
    if (atStart && _shift == _Shift.off) {
      _shift = _Shift.once;
      _shiftAuto = true;
    } else if (!atStart && _shiftAuto && _shift == _Shift.once) {
      _shift = _Shift.off;
      _shiftAuto = false;
    }
  }

  void _edited(String text) {
    _lastEdit = _clock.elapsedMilliseconds;
    _tail = _last(_tail + text);
  }

  // ---- Typing ----------------------------------------------------------------------------

  String _cased(String c) {
    if (_shift == _Shift.off || c == 'ß') return c;
    final upper = c.toUpperCase();
    return upper.length == c.length ? upper : c;
  }

  void _type(String text, Offset touch) {
    if ((_ctrl || _alt) && RegExp(r'^[A-Za-z0-9]$').hasMatch(text)) {
      // A capital adds Shift (Ctrl+Shift+V), but not one from automatic capitals.
      final key = _shiftAuto ? text.toLowerCase() : text;
      widget.onKey?.call(ShellOskKeyIntent.key(key, ctrl: _ctrl, alt: _alt));
      _ctrl = _alt = false;
      if (_shift == _Shift.once) _shift = _Shift.off;
      _shiftAuto = false;
      _endWord();
      _redraw();
      return;
    }
    widget.onKey?.call(ShellOskKeyIntent.text(text));
    _edited(text);
    if (_wordChar.hasMatch(text)) {
      if (_word.isEmpty) _manualCapital = _shift != _Shift.off && !_shiftAuto;
      _word += text;
      _touches.add(touch);
      _predict();
    } else {
      _endWord();
    }
    if (_shift == _Shift.once) {
      _shift = _Shift.off;
      _shiftAuto = false;
    }
    _autoShift();
    _redraw();
  }

  void _space() {
    widget.onKey?.call(ShellOskKeyIntent.space(ctrl: _ctrl, alt: _alt));
    _ctrl = _alt = false;
    _edited(' ');
    _endWord();
    _autoShift();
    _redraw();
  }

  void _enter() {
    widget.onKey?.call(ShellOskKeyIntent.enter(ctrl: _ctrl, alt: _alt));
    _ctrl = _alt = false;
    _edited('\n');
    _endWord();
    _autoShift();
    _redraw();
  }

  void _backspace() {
    final modified = _ctrl || _alt;
    widget.onKey?.call(ShellOskKeyIntent.backspace(ctrl: _ctrl, alt: _alt));
    _ctrl = _alt = false;
    _lastEdit = _clock.elapsedMilliseconds;
    if (modified) {
      _tail = '';
      _endWord();
    } else {
      if (_tail.isNotEmpty) _tail = _tail.substring(0, _tail.length - 1);
      if (_word.isNotEmpty) {
        _word = _word.substring(0, _word.length - 1);
        if (_touches.isNotEmpty) _touches.removeLast();
        _predict();
      }
    }
    _autoShift();
    _redraw();
  }

  void _named(String keysym) {
    widget.onKey?.call(ShellOskKeyIntent.key(keysym, ctrl: _ctrl, alt: _alt));
    _ctrl = _alt = false;
    // The cursor may have moved: what is before it shows with the editor's next state.
    _lastEdit = _clock.elapsedMilliseconds;
    _tail = '';
    _endWord();
    _redraw();
  }

  void _endWord() {
    _word = '';
    _touches.clear();
    _manualCapital = false;
    _correction = null;
    _serial++;
    if (_strip.value.isNotEmpty) _strip.value = const [];
  }

  void _predict() {
    final ask = widget.onPredict;
    if (_word.isEmpty || ask == null || !_predicts) {
      if (_strip.value.isNotEmpty) _strip.value = const [];
      return;
    }
    final known = _touches.length == _word.runes.length;
    ask(
      ShellOskWordRequest(
        serial: ++_serial,
        word: _word,
        touchX: known ? [for (final t in _touches) t.dx] : const [],
        touchY: known ? [for (final t in _touches) t.dy] : const [],
        manualCapital: _manualCapital,
      ),
    );
  }

  void _onPrediction(DenialTextPrediction prediction) {
    if (prediction.serial != _serial || prediction.word != _word) return;
    final words = <String>[];
    void add(String? word) {
      if (word != null && word.isNotEmpty && word != _word && !words.contains(word)) {
        words.add(word);
      }
    }

    add(prediction.correction);
    prediction.suggestions.forEach(add);
    _correction = prediction.correction;
    _strip.value = words.take(3).toList();
    final typed = _word.toLowerCase();
    _nextFor = _word;
    _next = {
      for (final word in [prediction.correction, ...prediction.suggestions])
        if (word != null && word.length > typed.length && word.toLowerCase().startsWith(typed))
          word[typed.length].toLowerCase(),
    };
  }

  void _pick(String word) {
    if (_word.isEmpty) return;
    widget.onKeyDown?.call();
    var text = word;
    final first = _word[0];
    if (first != first.toLowerCase() && text.isNotEmpty) {
      text = text[0].toUpperCase() + text.substring(1);
    }
    widget.onKey?.call(ShellOskKeyIntent.replace(_word, '$text '));
    _edited('$text ');
    _endWord();
    _autoShift();
    _redraw();
  }

  /// Ctrl and a letter, as the strip's Copy and Paste send them: a capital adds Shift.
  void _chord(String letter) {
    widget.onKeyDown?.call();
    widget.onKey?.call(ShellOskKeyIntent.key(letter, ctrl: true));
    _ctrl = _alt = false;
    _endWord();
    _redraw();
  }

  // ---- Touch -----------------------------------------------------------------------------

  /// The key under [p]. With [likely], as other keyboards do, a letter that continues a
  /// predicted word takes a touch up to a third of a key into a neighbour that does not; the
  /// keys are drawn as always.
  _Placed? _at(Offset p, {bool likely = false}) {
    final under = _under(p);
    if (!likely || under == null || under.key.kind != _Kind.char || _nextFor != _word) return under;
    if (_next.contains(under.key.value.toLowerCase())) return under;
    _Placed? best;
    var bestDistance = double.infinity;
    for (final row in _placed) {
      for (final placed in row) {
        if (placed.key.kind != _Kind.char || !_next.contains(placed.key.value.toLowerCase())) continue;
        final reach = Rect.fromCenter(
          center: placed.hit.center,
          width: placed.hit.width + _unit * 2 / 3,
          height: placed.hit.height + _rowHeight * 2 / 3,
        );
        if (!reach.contains(p)) continue;
        final d = (placed.rect.center - p).distanceSquared;
        if (d < bestDistance) {
          bestDistance = d;
          best = placed;
        }
      }
    }
    return best ?? under;
  }

  _Placed? _under(Offset p) {
    _Placed? best;
    var bestDistance = double.infinity;
    for (final row in _placed) {
      for (final placed in row) {
        if (placed.hit.contains(p)) return placed;
        final d = (placed.rect.center - p).distanceSquared;
        if (d < bestDistance) {
          bestDistance = d;
          best = placed;
        }
      }
    }
    return best;
  }

  /// Where a key was touched, in key pitches from its centre, for the dictionary.
  Offset _offset(_Press press) {
    final c = press.placed.rect.center;
    return Offset((press.at.dx - c.dx) / _unit, (press.at.dy - c.dy) / _rowHeight);
  }

  void _down(PointerDownEvent event) {
    final placed = _at(event.localPosition, likely: true);
    if (placed == null) return;
    widget.onKeyDown?.call();
    // Rolling over: a key still held is typed now, before this one.
    for (final other in _presses.values) {
      if (!other.done && other.alts == null && other.placed.key.kind == _Kind.char) {
        other.timer?.cancel();
        other.done = true;
        _type(_cased(other.placed.key.value), _offset(other));
      }
    }
    final press = _Press(placed, event.localPosition);
    _presses[event.pointer] = press;
    final key = placed.key;
    switch (key.kind) {
      case _Kind.char:
        final alts = _accents[key.value.toLowerCase()];
        if (alts != null) {
          press.timer = Timer(const Duration(milliseconds: 320), () {
            if (press.done) return;
            press.alts = [for (final a in alts) _cased(a)];
            press.pick = 0;
            widget.onKeyDown?.call();
            _redraw();
          });
        }
      case _Kind.backspace:
        _backspace();
        _startRepeat(_backspace);
      case _Kind.key:
        if (const {'Left', 'Right', 'Up', 'Down'}.contains(key.value)) {
          _named(key.value);
          _startRepeat(() => _named(key.value));
          press.done = true;
        }
      case _Kind.shift:
        final now = _clock.elapsedMilliseconds;
        if (_shift == _Shift.once && !_shiftAuto && now - _lastShiftTap < 350) {
          _shift = _Shift.locked;
        } else {
          _shift = _shift == _Shift.off ? _Shift.once : _Shift.off;
        }
        _shiftAuto = false;
        _lastShiftTap = now;
      case _Kind.space || _Kind.enter || _Kind.layer || _Kind.ctrl || _Kind.alt:
        break;
    }
    _redraw();
  }

  void _startRepeat(VoidCallback action) {
    _repeat?.cancel();
    _repeat = Timer(const Duration(milliseconds: 380), () {
      _repeat = Timer.periodic(const Duration(milliseconds: 55), (_) => action());
    });
  }

  void _move(PointerMoveEvent event) {
    final press = _presses[event.pointer];
    if (press == null) return;
    press.at = event.localPosition;
    final key = press.placed.key;
    if (press.alts != null) {
      final pick = _altCells(press).indexWhere((cell) => event.localPosition.dx < cell.right);
      final next = pick < 0 ? press.alts!.length - 1 : pick;
      if (next != press.pick) {
        press.pick = next;
        _redraw();
      }
      return;
    }
    if (key.kind == _Kind.space) {
      // Sliding along the space bar moves the cursor.
      final step = _unit * 0.7;
      while ((press.at.dx - press.anchor).abs() >= step) {
        final right = press.at.dx > press.anchor;
        press.anchor += right ? step : -step;
        press.done = true;
        _named(right ? 'Right' : 'Left');
      }
      return;
    }
    if (key.kind == _Kind.char && !press.done) {
      // A finger that slides on to another letter types that one.
      final under = _at(event.localPosition);
      if (under != null && under != press.placed && under.key.kind == _Kind.char) {
        press.timer?.cancel();
        press.placed = under;
        _redraw();
      }
    }
  }

  void _up(PointerUpEvent event) {
    final press = _presses.remove(event.pointer);
    if (press == null) return;
    press.timer?.cancel();
    final key = press.placed.key;
    switch (key.kind) {
      case _Kind.char:
        if (!press.done) {
          final alts = press.alts;
          _type(alts != null ? alts[press.pick] : _cased(key.value), _offset(press));
        }
      case _Kind.backspace:
        _repeat?.cancel();
      case _Kind.key:
        _repeat?.cancel();
        if (!press.done) _named(key.value);
      case _Kind.space:
        if (!press.done) _space();
      case _Kind.enter:
        _enter();
      case _Kind.layer:
        setState(() => _layer = _Layer.values.byName(key.value));
      case _Kind.ctrl || _Kind.alt:
        if (key.kind == _Kind.ctrl) {
          _ctrl = !_ctrl;
        } else {
          _alt = !_alt;
        }
        // Back to the letters for the key that goes with it.
        if (_ctrl || _alt) setState(() => _layer = _Layer.letters);
      case _Kind.shift:
        break;
    }
    _redraw();
  }

  void _cancel(PointerCancelEvent event) {
    final press = _presses.remove(event.pointer);
    press?.timer?.cancel();
    _repeat?.cancel();
    _redraw();
  }

  // ---- Layout ----------------------------------------------------------------------------

  void _layout(Size size, EdgeInsets pad) {
    final all = _rows[_layer]!;
    final letters = _layer == _Layer.letters || _layer == _Layer.symbols;
    final terminal = letters && _terminal(widget);
    final rows = [
      if (terminal) _terminalRow,
      ...(letters && !widget.numberRow ? all.sublist(1) : all),
    ];
    // The terminal keys, the number row and the more layer's top row are lower than the rest.
    final shortRows = {
      if (terminal) _terminalRow,
      if (_layer == _Layer.more || (letters && widget.numberRow)) all.first,
    };
    final weights = [for (final row in rows) shortRows.contains(row) ? 0.78 : 1.0];
    const gapX = 5.0;
    const gapY = 7.0;
    final width = size.width - pad.horizontal;
    final height = size.height - pad.vertical - gapY * (rows.length - 1);
    final unitHeight = height / weights.reduce((a, b) => a + b);
    _unit = width / 11;
    _rowHeight = unitHeight;
    var y = pad.top;
    final placed = <List<_Placed>>[];
    for (var i = 0; i < rows.length; i++) {
      final row = rows[i];
      final h = unitHeight * weights[i];
      final total = row.fold(0.0, (sum, key) => sum + key.width) * _unit;
      var x = pad.left + (width - total) / 2;
      final line = <_Placed>[];
      for (var j = 0; j < row.length; j++) {
        final w = row[j].width * _unit;
        final hit = Rect.fromLTRB(
          j == 0 ? 0 : x,
          i == 0 ? 0 : y - gapY / 2,
          j == row.length - 1 ? size.width : x + w,
          i == rows.length - 1 ? size.height : y + h + gapY / 2,
        );
        line.add(_Placed(row[j], Rect.fromLTWH(x + gapX / 2, y, w - gapX, h), hit));
        x += w;
      }
      placed.add(line);
      y += h + gapY;
    }
    _placed = placed;
    if (size != _size) {
      for (final label in _labels.values) {
        label.dispose();
      }
      _labels.clear();
    }
    _size = size;
    _placedLayer = _layer;
  }

  List<Rect> _altCells(_Press press) {
    final alts = press.alts!;
    final key = press.placed.rect;
    final w = math.max(_unit * 1.1, 40.0);
    final h = _rowHeight * 1.05;
    final total = w * alts.length;
    final left = (key.center.dx - w / 2).clamp(4.0, math.max(4.0, _size.width - total - 4)).toDouble();
    final top = key.top - h - 6;
    return [for (var i = 0; i < alts.length; i++) Rect.fromLTWH(left + i * w, top, w, h)];
  }

  TextPainter _label(String text, double size, Color color, [FontWeight weight = FontWeight.w400]) {
    final id = '$text|${size.toStringAsFixed(1)}|${color.toARGB32()}|${weight.value}';
    return _labels[id] ??= TextPainter(
      text: TextSpan(
        text: text,
        style: TextStyle(fontFamily: _font, fontSize: size, color: color, fontWeight: weight, height: 1.0),
      ),
      textDirection: TextDirection.ltr,
      maxLines: 1,
    )..layout();
  }

  String get _enterLabel => switch (_input?.active == true ? _input!.enterAction : null) {
    DenialTextInputEnterAction.go => 'Go',
    DenialTextInputEnterAction.search => 'Search',
    DenialTextInputEnterAction.send => 'Send',
    DenialTextInputEnterAction.next => 'Next',
    DenialTextInputEnterAction.done => 'Done',
    DenialTextInputEnterAction.previous => 'Back',
    _ => '',
  };

  static String _doneLabel(String label) => switch (label) {
    'Paste' => 'Pasted',
    'Select all' => 'Selected',
    _ => 'Copied',
  };

  // ---- Widgets ---------------------------------------------------------------------------

  Widget _stripView(double height) {
    Widget strip = SizedBox(
      height: height,
      child: ValueListenableBuilder<List<String>>(
        valueListenable: _strip,
        builder: (context, words, _) => Row(
          children: [
            if (words.isEmpty && widget.clipboard)
              for (final (label, letter) in _terminals.contains(widget.appId)
                  ? const [('Copy output', 'Y'), ('Paste', 'V')]
                  : const [('Select all', 'a'), ('Copy', 'c'), ('Paste', 'v')])
                Expanded(
                  child: GestureDetector(
                    behavior: HitTestBehavior.opaque,
                    onTap: () {
                      _chord(letter);
                      _done.value = label;
                      _doneTimer?.cancel();
                      _doneTimer = Timer(const Duration(milliseconds: 900), () => _done.value = null);
                    },
                    child: Center(
                      child: ValueListenableBuilder<String?>(
                        valueListenable: _done,
                        builder: (context, done, _) => AnimatedContainer(
                          duration: const Duration(milliseconds: 120),
                          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
                          decoration: BoxDecoration(
                            color: done == label ? _accent.withAlpha(48) : const Color(0x00000000),
                            borderRadius: BorderRadius.circular(14),
                          ),
                          child: Text(
                            done == label ? _doneLabel(label) : label,
                            style: TextStyle(
                              fontFamily: _font,
                              fontSize: 16,
                              color: done == label ? _accent : _dim,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
            for (final word in words)
              Expanded(
                child: GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: () => _pick(word),
                  child: Center(
                    child: Text(
                      word,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontFamily: _font,
                        fontSize: 18,
                        color: word == _correction ? _accent : _ink,
                        fontWeight: word == _correction ? FontWeight.w600 : FontWeight.w400,
                      ),
                    ),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
    if (widget.onStripDragStart != null ||
        widget.onStripDragUpdate != null ||
        widget.onStripDragEnd != null) {
      strip = GestureDetector(
        behavior: HitTestBehavior.opaque,
        onVerticalDragStart: (_) => widget.onStripDragStart?.call(),
        onVerticalDragUpdate: (details) => widget.onStripDragUpdate?.call(details.delta.dy),
        onVerticalDragEnd: (details) => widget.onStripDragEnd?.call(details.primaryVelocity ?? 0.0),
        onVerticalDragCancel: () => widget.onStripDragCancel?.call(),
        child: strip,
      );
    }
    return strip;
  }

  @override
  Widget build(BuildContext context) {
    final deck = widget.presentation == ShellOskPresentation.deck;
    final safeBottom = deck ? 0.0 : MediaQuery.paddingOf(context).bottom;
    return ColoredBox(
      color: _bg,
      child: LayoutBuilder(
        builder: (context, constraints) {
          final stripHeight = widget.predictions == null
              ? 0.0
              : deck
              ? (constraints.maxHeight * 0.13)
                    .clamp(34.0, ReferenceShellMetrics.oskSuggestionStripHeight)
                    .toDouble()
              : ReferenceShellMetrics.oskSuggestionStripHeight;
          final size = Size(constraints.maxWidth, math.max(0.0, constraints.maxHeight - stripHeight));
          if (size != _size || _placedLayer != _layer) {
            _layout(size, EdgeInsets.fromLTRB(3, 2, 3, deck ? 6 : math.max(safeBottom + 6, 26)));
          }
          return Column(
            children: [
              _stripView(stripHeight),
              Semantics(
                label: 'Keyboard',
                child: Listener(
                  behavior: HitTestBehavior.opaque,
                  onPointerDown: _down,
                  onPointerMove: _move,
                  onPointerUp: _up,
                  onPointerCancel: _cancel,
                  child: CustomPaint(size: size, painter: _KeysPainter(this)),
                ),
              ),
            ],
          );
        },
      ),
    );
  }
}

class _KeysPainter extends CustomPainter {
  _KeysPainter(this.s) : super(repaint: s._repaint);
  final _TetrisKeyboardState s;

  @override
  void paint(Canvas canvas, Size size) {
    final held = {for (final press in s._presses.values) press.placed};
    final letterSize = (s._rowHeight * 0.42).clamp(16.0, 27.0);
    final fill = Paint();
    for (var i = 0; i < s._placed.length; i++) {
      for (final placed in s._placed[i]) {
        final key = placed.key;
        final down = held.contains(placed);
        final on = switch (key.kind) {
          _Kind.ctrl => s._ctrl,
          _Kind.alt => s._alt,
          _Kind.shift => s._shift == _Shift.locked,
          _Kind.enter => true,
          _ => false,
        };
        fill.color = on
            ? (down ? _accentDown : _accent)
            : down
            ? _downFill
            : (key.kind == _Kind.char || key.kind == _Kind.space ? _keyFill : _modFill);
        final r = placed.rect;
        canvas.drawRRect(RRect.fromRectAndRadius(r, const Radius.circular(9)), fill);
        final ink = on ? _bg : _ink;
        switch (key.kind) {
          case _Kind.char:
            final small = i == 0 && s._layer != _Layer.numbers;
            _center(canvas, s._label(s._cased(key.label), small ? letterSize * 0.86 : letterSize, ink), r);
          case _Kind.shift:
            _shiftIcon(canvas, r.center, s._rowHeight * 0.36, s._shift, ink);
          case _Kind.backspace:
            _backIcon(canvas, r.center, s._rowHeight * 0.36, ink);
          case _Kind.enter:
            final label = s._enterLabel;
            if (label.isEmpty) {
              _enterIcon(canvas, r.center, s._rowHeight * 0.36, ink);
            } else {
              _center(canvas, s._label(label, 16, ink, FontWeight.w600), r);
            }
          case _Kind.space:
            final armed = [if (s._ctrl) 'Ctrl', if (s._alt) 'Alt'].join(' + ');
            _center(
              canvas,
              armed.isEmpty ? s._label('Deutsch', 13, _dim) : s._label(armed, 14, _accent, FontWeight.w600),
              r,
            );
          case _Kind.layer || _Kind.key || _Kind.ctrl || _Kind.alt:
            // The arrows are one glyph: letter size, so they read at a glance.
            final labelSize = key.label.length == 1 ? letterSize : 15.0;
            _center(canvas, s._label(key.label, labelSize, ink, FontWeight.w500), r);
        }
      }
    }
    // Over the keys: the letter under each finger, and the accents of a long press.
    for (final press in s._presses.values) {
      final key = press.placed.key;
      if (press.alts != null) {
        final cells = s._altCells(press);
        for (var i = 0; i < cells.length; i++) {
          final picked = i == press.pick;
          fill.color = picked ? _accent : _modFill;
          canvas.drawRRect(RRect.fromRectAndRadius(cells[i].deflate(1.5), const Radius.circular(8)), fill);
          _center(canvas, s._label(press.alts![i], letterSize, picked ? _bg : _ink), cells[i]);
        }
      } else if (s.widget.showKeyPopup && key.kind == _Kind.char && !press.done) {
        final r = press.placed.rect;
        final w = math.max(r.width * 1.15, s._unit * 1.2);
        final h = s._rowHeight * 1.12;
        final left = (r.center.dx - w / 2).clamp(2.0, math.max(2.0, size.width - w - 2)).toDouble();
        final bubble = Rect.fromLTWH(left, r.top - h - 4, w, h);
        fill.color = _modFill;
        canvas.drawRRect(RRect.fromRectAndRadius(bubble, const Radius.circular(10)), fill);
        canvas.drawRRect(
          RRect.fromRectAndRadius(bubble.deflate(0.75), const Radius.circular(10)),
          Paint()
            ..color = _accent
            ..style = PaintingStyle.stroke
            ..strokeWidth = 1.5,
        );
        _center(canvas, s._label(s._cased(key.label), letterSize * 1.35, _ink), bubble);
      }
    }
  }

  void _center(Canvas canvas, TextPainter label, Rect r) =>
      label.paint(canvas, r.center - Offset(label.width / 2, label.height / 2));

  Paint _stroke(Color color, double size) => Paint()
    ..color = color
    ..style = PaintingStyle.stroke
    ..strokeWidth = math.max(1.6, size * 0.11)
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round;

  void _shiftIcon(Canvas canvas, Offset c, double s, _Shift shift, Color color) {
    final h = s / 2;
    final path = Path()
      ..moveTo(c.dx, c.dy - h)
      ..lineTo(c.dx + h, c.dy)
      ..lineTo(c.dx + h * 0.45, c.dy)
      ..lineTo(c.dx + h * 0.45, c.dy + h * 0.8)
      ..lineTo(c.dx - h * 0.45, c.dy + h * 0.8)
      ..lineTo(c.dx - h * 0.45, c.dy)
      ..lineTo(c.dx - h, c.dy)
      ..close();
    if (shift == _Shift.off) {
      canvas.drawPath(path, _stroke(color, s));
    } else {
      canvas.drawPath(path, Paint()..color = color);
      canvas.drawPath(path, _stroke(color, s));
    }
    if (shift == _Shift.locked) {
      canvas.drawLine(
        Offset(c.dx - h * 0.45, c.dy + h * 1.25),
        Offset(c.dx + h * 0.45, c.dy + h * 1.25),
        _stroke(color, s),
      );
    }
  }

  void _backIcon(Canvas canvas, Offset c, double s, Color color) {
    final w = s * 0.62;
    final h = s * 0.4;
    final paint = _stroke(color, s);
    canvas.drawPath(
      Path()
        ..moveTo(c.dx - w, c.dy)
        ..lineTo(c.dx - w * 0.45, c.dy - h)
        ..lineTo(c.dx + w, c.dy - h)
        ..lineTo(c.dx + w, c.dy + h)
        ..lineTo(c.dx - w * 0.45, c.dy + h)
        ..close(),
      paint,
    );
    final x = c.dx + w * 0.22;
    final d = h * 0.42;
    canvas.drawLine(Offset(x - d, c.dy - d), Offset(x + d, c.dy + d), paint);
    canvas.drawLine(Offset(x + d, c.dy - d), Offset(x - d, c.dy + d), paint);
  }

  void _enterIcon(Canvas canvas, Offset c, double s, Color color) {
    final w = s * 0.55;
    final paint = _stroke(color, s);
    canvas.drawPath(
      Path()
        ..moveTo(c.dx + w, c.dy - s * 0.4)
        ..lineTo(c.dx + w, c.dy + s * 0.12)
        ..lineTo(c.dx - w, c.dy + s * 0.12),
      paint,
    );
    canvas.drawPath(
      Path()
        ..moveTo(c.dx - w + s * 0.3, c.dy - s * 0.18)
        ..lineTo(c.dx - w, c.dy + s * 0.12)
        ..lineTo(c.dx - w + s * 0.3, c.dy + s * 0.42),
      paint,
    );
  }

  @override
  bool shouldRepaint(_KeysPainter old) => true;
}
