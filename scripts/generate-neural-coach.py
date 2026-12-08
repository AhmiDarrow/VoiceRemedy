"""Render the coach's lines as bundled speech, silently; no audio device or service is used.

Setup: uv venv .voice-env --python 3.12
uv pip install --python .voice-env/Scripts/python.exe kokoro-onnx==0.6.1 soundfile==0.14.0
Run download-voice-models.py first, then this script with that Python.

Each line is rendered a sentence at a time and joined with pauses this script sets, because a
line rendered as one string runs its sentences together and reads like a script. Very short
sentences are rendered with their neighbour (the voice is unsteady on a few words alone). Every
clip is brought to the same loudness, so no line jumps out. A line whose text and settings have
not changed keeps its clip.
"""
import hashlib
import json
import re
from pathlib import Path
import numpy as np
import onnxruntime as ort
import soundfile as sf
from kokoro_onnx import Kokoro

ROOT = Path(__file__).resolve().parents[1]
VOICE, SPEED = 'af_heart', 0.86
GAP = 0.42          # seconds of quiet between sentences
SHORT = 26          # a sentence shorter than this many characters is rendered with its neighbour
LOUDNESS = 0.075    # the RMS every clip is brought to (about -22.5 dBFS), under a 0.89 peak
SETTINGS = {'engine': 'Kokoro-82M v1.0', 'voice': VOICE, 'speed': SPEED, 'gap': GAP, 'short': SHORT, 'loudness': LOUDNESS}


def lines():
    """The coach's lines from src/lessons.ts: `key: "text",` rows of the coachText object."""
    source = (ROOT / 'src/lessons.ts').read_text(encoding='utf-8').split('export const coachText', 1)[1]
    block = source.split('\n}', 1)[0]
    found = re.findall(r'''^\s+(?:'([^']+)'|(\w+)): ("(?:[^"\\]|\\.)*"),?$''', block, re.M)
    rows = [row for row in block.splitlines()[1:] if row.strip()]
    if len(found) != len(rows):
        raise ValueError('%d of %d coachText rows are not written as key: "text",' % (len(rows) - len(found), len(rows)))
    return [(quoted or plain, json.loads(text)) for quoted, plain, text in found]


def pieces(text):
    """The line as the stretches to render: sentences, the short ones kept with a neighbour."""
    sentences = [s.strip() for s in re.split(r'(?<=[.?!])\s+', text) if s.strip()]
    out = []
    for sentence in sentences:
        if out and (len(sentence) < SHORT or len(out[-1]) < SHORT):
            out[-1] += ' ' + sentence
        else:
            out.append(sentence)
    return out


def trimmed(samples, rate):
    """Without the quiet before the first sound and after the last, bar a breath of each."""
    loud = np.flatnonzero(np.abs(samples) > 0.004)
    if loud.size == 0:
        raise ValueError('silence')
    start = max(0, loud[0] - int(0.03 * rate))
    end = min(len(samples), loud[-1] + int(0.15 * rate))
    return samples[start:end]


def faded(samples, rate):
    edge = int(0.008 * rate)
    samples = samples.copy()
    samples[:edge] *= np.linspace(0, 1, edge, dtype=np.float32)
    samples[-edge:] *= np.linspace(1, 0, edge, dtype=np.float32)
    return samples


def main():
    options = ort.SessionOptions()
    options.intra_op_num_threads = 4
    session = ort.InferenceSession(str(ROOT / '.voice-models/kokoro-v1.0.onnx'), sess_options=options, providers=['CPUExecutionProvider'])
    engine = Kokoro.from_session(session, str(ROOT / '.voice-models/voices-v1.0.bin'))
    stage = ROOT / '.voice-models/rendered'
    stage.mkdir(exist_ok=True)
    manifest = dict(SETTINGS, clips={})
    previous_path = ROOT / 'public/coach/manifest.json'
    previous = json.loads(previous_path.read_text(encoding='utf-8')) if previous_path.exists() else {}
    same_settings = all(previous.get(k) == v for k, v in SETTINGS.items())
    entries = lines()
    if len(entries) < 40:
        raise ValueError('Only %d lines were read from src/lessons.ts: its format has changed' % len(entries))
    for key, text in entries:
        existing = ROOT / 'public/coach' / (key + '.wav')
        old = previous.get('clips', {}).get(key, {})
        if same_settings and old.get('text') == text and existing.exists() and hashlib.sha256(existing.read_bytes()).hexdigest() == old.get('sha256'):
            manifest['clips'][key] = old
            (stage / existing.name).write_bytes(existing.read_bytes())
            continue
        parts, rate = [], 24000
        for piece in pieces(text):
            # Spell sung vowels so the speech engine pronounces the intended sound.
            spoken = re.sub(r'\boo\b', 'ooh', piece)
            samples, rate = engine.create(spoken, voice=VOICE, speed=SPEED, lang='en-us')
            samples = np.asarray(samples, dtype=np.float32)
            if not np.isfinite(samples).all() or np.max(np.abs(samples)) < .01:
                raise ValueError('Invalid audio: ' + key)
            if parts:
                parts.append(np.zeros(int(GAP * rate), dtype=np.float32))
            parts.append(faded(trimmed(samples, rate), rate))
        samples = np.concatenate(parts)
        voiced = samples[np.abs(samples) > 0.01]
        samples = samples * (LOUDNESS / float(np.sqrt(np.mean(voiced ** 2))))
        samples = samples * min(1.0, .89 / float(np.max(np.abs(samples))))
        path = stage / (key + '.wav')
        sf.write(path, samples, rate, subtype='PCM_16')
        duration = len(samples) / rate
        words = len(text.split())
        if duration < .3 or duration > 110:
            raise ValueError('Clip length out of bounds: ' + key)
        manifest['clips'][key] = {'seconds': round(duration, 3), 'text': text, 'sha256': hashlib.sha256(path.read_bytes()).hexdigest()}
        print('%-13s %5.1f s  %4.1f words/s  %d parts' % (key, duration, words / duration, len(pieces(text))), flush=True)
    # Publish only after every clip succeeds, so failed generation preserves the old set.
    for old in (ROOT / 'public/coach').glob('*.wav'):
        if old.stem not in manifest['clips']:
            old.unlink()
    for key in manifest['clips']:
        path = stage / (key + '.wav')
        (ROOT / 'public/coach' / path.name).write_bytes(path.read_bytes())
    previous_path.write_text(json.dumps(manifest, indent=2), encoding='utf-8')
    print('Published ' + str(len(entries)) + ' coach clips.', flush=True)


if __name__ == '__main__':
    main()
