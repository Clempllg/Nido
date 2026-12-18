import { describe, expect, it } from 'vitest';
import { sendMessage } from './chats';

describe('sendMessage images', () => {
  it('rejects anything but PNG/JPEG data URLs before reaching the backend', async () => {
    await expect(
      sendMessage('c', 'hi', () => {}, ['https://example.com/x.png'])
    ).rejects.toMatchObject({ code: 'InvalidInput' });
    await expect(
      sendMessage('c', 'hi', () => {}, ['data:image/svg+xml;base64,PHN2Zz4='])
    ).rejects.toMatchObject({ code: 'InvalidInput' });
  });
});
