import { test, expect, type Page } from '@playwright/test';

async function boot(page: Page, compact = false, live = true, failure: string | null = null) {
  await page.addInitScript(({ compact, live, failure }) => {
    localStorage.setItem('nyx-vox-ui-settings', JSON.stringify({
      version: 0, state: { compactResultWindow: compact, liveStreamPreview: live },
    }));

    const handlers = new Map<number, (event: unknown) => void>();
    const subscriptions = new Map<number, string>();
    const report = {
      id: 'layout-test', timestamp: Date.now(), engine: 'whisper', target_app: 'Notes',
      final_text: 'Transcript from history', raw_text: 'Original transcript from history',
    };

    Object.assign(window, {
      __TAURI_INTERNALS__: {
        metadata: { currentWindow: { label: 'main' } },
        transformCallback(callback: (event: unknown) => void) {
          const id = handlers.size + 1;
          handlers.set(id, callback);
          return id;
        },
        async invoke(command: string, args: { handler: number; event: string; eventId: number }) {
          switch (command) {
            case 'plugin:event|listen':
              subscriptions.set(args.handler, args.event);
              return args.handler;
            case 'plugin:event|unlisten':
              subscriptions.delete(args.eventId);
              return;
            case 'get_welcome_seen':
            case 'check_accessibility':
            case 'check_microphone_permission':
              return true;
            case 'get_all_settings':
              return { appLanguage: 'en', autoPaste: failure !== null, sttMode: failure ? 'elevenlabs' : 'whisper' };
            case 'get_app_language':
              return 'en';
            case 'get_platform':
              return 'macos';
            case 'get_nemotron_status':
              return { available: false, downloading: false, progress: 0 };
            case 'check_model_available':
              return false;
            case 'get_api_key':
              return '';
            case 'get_whisper_model_type':
              return 'small';
            case 'get_azure_speech_config':
              return { endpoint: '', deployment: '' };
            case 'get_history_settings':
              return [false, '30d'];
            case 'get_history':
              return [report];
            case 'stop_recording':
              await new Promise(resolve => setTimeout(resolve, 600));
              if (failure) throw failure;
              return 'Transcript from current dictation';
          }
        },
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      dispatchTestEvent(event: string, payload?: unknown) {
        subscriptions.forEach((name, id) => {
          if (name === event) handlers.get(id)?.({ event, payload, id });
        });
      },
    });
  }, { compact, live, failure });
}

async function emit(page: Page, event: string, payload?: string | number) {
  await page.evaluate(({ event, payload }) => {
    (window as Window & { dispatchTestEvent?: (event: string, payload?: string | number) => void })
      .dispatchTestEvent?.(event, payload);
  }, { event, payload });
}

async function windowSize(page: Page, width: number, height: number) {
  await page.setViewportSize({ width, height });
  const shell = page.locator('main > div').first();
  await expect(shell).toHaveCSS('width', `${width}px`);
  await expect(shell).toHaveCSS('height', `${height}px`);
  return shell;
}

test('compact dictation keeps a centered visual in all three 36×36 states', async ({ page }) => {
  await boot(page, true);
  await page.goto('/');
  const shell = await windowSize(page, 36, 36);
  const start = shell.getByRole('button', { name: 'Start recording' });
  await expect(start).toBeVisible();
  expect(await start.boundingBox()).toEqual({ x: 0, y: 0, width: 36, height: 36 });

  await start.click();
  const stop = shell.getByRole('button', { name: 'Stop recording' });
  const wave = stop.locator('[data-waveform]');
  await expect(wave.locator('span')).toHaveCount(5);
  await expect(wave).toHaveCSS('width', '18px');
  await expect(wave.locator('span').nth(2)).toHaveCSS('height', '16px');
  const centerBar = wave.locator('span').nth(2);
  const barHeight = async () => (await centerBar.boundingBox())?.height ?? 0;
  await expect.poll(barHeight).toBeCloseTo(2, 0);
  await emit(page, 'audio-level', 0.045);
  await expect.poll(barHeight).toBeGreaterThan(8);
  await emit(page, 'audio-level', 0.004);
  await expect.poll(barHeight).toBeCloseTo(2, 0);
  await expect(shell).toHaveText('');

  await stop.click();
  const indicator = shell.getByRole('button', { name: 'Cancel processing' });
  await expect(indicator).toHaveAttribute('title', 'Processing…');
  await expect(indicator.locator('span span')).toHaveCount(3);
  await expect(shell).toHaveText('');
});

test('ElevenLabs quota errors are visible even when compact dictation and auto-paste are enabled', async ({ page }) => {
  await boot(page, true, true, 'ELEVENLABS:quota');
  await page.goto('/');
  const shell = await windowSize(page, 36, 36);
  await shell.getByRole('button', { name: 'Start recording' }).click();
  await emit(page, 'interim-transcription', 'Recognized before the failure');
  await shell.getByRole('button', { name: 'Stop recording' }).click();

  await expect(shell).toHaveCSS('width', '400px');
  await page.setViewportSize({ width: 400, height: 300 });
  await expect(shell.getByRole('alert')).toHaveText('ElevenLabs has reached a credit or usage limit. Check your subscription.');
  await expect(shell.getByText('Recognized before the failure')).toBeVisible();
  await shell.getByRole('button', { name: 'Start recording' }).click();
  await expect(shell.getByRole('alert')).toHaveCount(0);
});

test('standard recording uses the 240px waveform with seven bars and a separate close button', async ({ page }) => {
  await boot(page, false, false);
  await page.goto('/');
  await windowSize(page, 168, 48);
  await page.getByRole('button', { name: 'Start recording' }).click();
  await windowSize(page, 240, 48);
  const wave = page.locator('[data-waveform]');
  await expect(wave.locator('span')).toHaveCount(7);
  await expect(wave).toHaveCSS('width', '52px');
  await expect(wave.locator('span').nth(2)).toHaveCSS('height', '20px');
  const centerBar = wave.locator('span').nth(2);
  const barHeight = async () => (await centerBar.boundingBox())?.height ?? 0;
  await expect.poll(barHeight).toBeCloseTo(2, 0);
  await emit(page, 'audio-level', 0.045);
  await expect.poll(barHeight).toBeGreaterThan(8);
  await emit(page, 'audio-level', 0.004);
  await expect.poll(barHeight).toBeCloseTo(2, 0);
  await page.getByRole('button', { name: 'CLOSE' }).click();
  await windowSize(page, 168, 48);
});

test('live dictation fits the 340px pill and opens a usable result and editor', async ({ page }) => {
  await boot(page);
  await page.goto('/');
  await windowSize(page, 168, 48);
  await page.getByRole('button', { name: 'Start recording' }).click();
  await windowSize(page, 340, 48);
  await emit(page, 'interim-transcription', 'Live dictation');
  await expect(page.getByText('Live dictation')).toBeVisible();
  await page.getByRole('button', { name: 'Stop recording' }).click();
  await expect(page.locator('[data-result-pane]')).toHaveText('Transcript from current dictation');
  await windowSize(page, 400, 180);
  await emit(page, 'formatting-status', 'error:changed');
  await expect(page.getByText('Formatting skipped')).toBeVisible();
  await page.getByTitle('Edit', { exact: true }).click();
  await windowSize(page, 400, 360);
  await expect(page.locator('textarea')).toHaveValue('Transcript from current dictation');
});

test('the 240px menu, 620×660 settings and 580×560 welcome preserve navigation and languages', async ({ page }) => {
  await boot(page);
  await page.goto('/');
  await windowSize(page, 168, 48);
  await page.getByRole('button', { name: 'Menu' }).click();
  const menu = await windowSize(page, 240, 222);
  const settings = menu.getByRole('button', { name: 'Settings' });
  const bounds = await settings.boundingBox();
  expect(bounds && bounds.y + bounds.height).toBeLessThanOrEqual(222);
  await settings.click();

  await windowSize(page, 620, 660);
  await page.getByRole('button', { name: 'EN', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Настройки' })).toBeVisible();
  await page.getByRole('button', { name: 'RU', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible();
  const sidebar = page.getByRole('complementary', { name: 'Settings' });
  const engineTab = sidebar.getByRole('button', { name: 'Engine', exact: true });
  const label = engineTab.getByText('Engine', { exact: true });
  await expect(sidebar).toHaveCSS('width', '56px');
  await expect(label).toHaveCSS('opacity', '0');
  await engineTab.hover();
  await expect(sidebar).toHaveCSS('width', '206px');
  await expect(label).toHaveCSS('opacity', '1');
  expect(await label.evaluate(element => element.getBoundingClientRect().right))
    .toBeLessThan((await sidebar.boundingBox())!.width);
  await engineTab.click();
  await page.mouse.move(500, 300);
  await expect(sidebar).toHaveCSS('width', '56px');
  await expect(label).toHaveCSS('opacity', '0');
  await page.keyboard.press('Shift+Tab');
  await expect(sidebar).toHaveCSS('width', '206px');
  await expect(page.getByRole('button', { name: /^Whisper Whisper/ })).toHaveAttribute('aria-pressed', 'true');

  await emit(page, 'open-welcome');
  await windowSize(page, 580, 560);
  await expect(page.getByRole('heading', { name: /welcome to nyx vox/i })).toBeVisible();
  await page.getByRole('button', { name: 'en', exact: true }).click();
  await expect(page.getByRole('heading', { name: /добро пожаловать/i })).toBeVisible();
});

test('the 520×580 history keeps real rows, search and details accessible', async ({ page }) => {
  await boot(page);
  await page.setViewportSize({ width: 520, height: 580 });
  await page.goto('/history');
  const transcript = page.getByText('Transcript from history', { exact: true });
  await expect(transcript).toBeVisible();
  const search = page.locator('input');
  await search.fill('missing');
  await expect(transcript).toHaveCount(0);
  await search.fill('Notes');
  await expect(transcript).toBeVisible();
  await transcript.click();
  await expect(page.getByText('Original transcript from history')).toBeVisible();
});
