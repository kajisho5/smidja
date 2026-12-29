"""Optional browser integration test. Run with python3 tests/review.py."""
import base64
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright

root = Path(__file__).resolve().parents[1]
exe = root / 'target/release/smidja'


def verify(browser, work, bpm):
    def run(*args):
        subprocess.run([exe, *args], cwd=work, check=True)

    run('score-scan', root / 'examples/scan.png', '1', 'page')
    page = browser.new_page(viewport={'width': 320, 'height': 780},
                            is_mobile=True, has_touch=True)
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    # Capture the exact 48 kHz buffer before device resampling.
    page.add_init_script("""
      const start = AudioBufferSourceNode.prototype.start;
      AudioBufferSourceNode.prototype.start = function(...args) {
        const bytes = new Uint8Array(this.buffer.getChannelData(0).buffer);
        let raw = '';
        for(let i=0;i<bytes.length;i+=8192)
          raw += String.fromCharCode(...bytes.subarray(i,i+8192));
        window.played = btoa(raw);
        document.body.dataset.ready = 'true';
        return start.apply(this,args);
      };
    """)
    url = 'http://127.0.0.1/index.html'
    page.route(url, lambda route: route.fulfill(path=work / 'page/index.html'))
    page.goto(url)
    page.set_default_timeout(5000)
    assert page.evaluate('document.documentElement.scrollWidth') <= 320

    def listen(button):
        page.evaluate('delete document.body.dataset.ready')
        page.tap('#' + button)
        page.locator('body[data-ready]').wait_for()
        return base64.b64decode(page.evaluate('window.played'))

    page.tap('#scan')
    page.locator('#next:focus').wait_for()
    page.keyboard.press('Space')
    assert page.inner_text('#bar').endswith('2 / 2')
    page.keyboard.press('Escape')
    assert page.get_attribute('#scan', 'aria-pressed') == 'false'
    page.tap('#prev')
    original = listen('before')
    page.tap('#keyUp')
    for _ in range(bpm - 120):
        page.tap('#bpmUp')
    assert original == listen('before')
    edited = listen('play')
    assert original != edited
    page.tap('#confirm')
    assert page.is_disabled('#session')
    page.tap('#next')
    page.tap('#atUp')
    page.tap('#add')
    second = listen('play')
    page.tap('#confirm')
    for button in ['session', 'save']:
        with page.expect_download() as item:
            page.tap('#' + button)
        item.value.save_as(work / item.value.suggested_filename)
    assert not errors, errors
    page.close()
    run('score-import', 'page/draft.json', 'approved.json', 'native.json')
    assert json.loads((work / 'Score.json').read_text()) == json.loads(
        (work / 'native.json').read_text())
    run('mix', 'native.json', 'native.wav')
    pcm = subprocess.check_output([
        'ffmpeg', '-v', 'error', '-i', 'native.wav', '-af', 'pan=mono|c0=c0',
        '-f', 'f32le', '-'], cwd=work)
    assert pcm == edited + second, (len(pcm), len(edited + second))
    print(bpm, 'BPM, identical project and', len(pcm) // 4, 'frames')


if __name__ == '__main__':
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=shutil.which('chromium'))
        for bpm in (120, 127):
            with tempfile.TemporaryDirectory() as folder:
                verify(browser, Path(folder), bpm)
        browser.close()
