import type { Dict } from '../../index';

export default {
  'errors.noConnection': 'このコンピューター上のブローカーに接続できません。停止している可能性があります。ウィンドウを閉じて、スタートメニューの「Vaultwarden MCP Broker」を開いてください。',
  'errors.timeout': 'ブローカーが時間内に応答しませんでした。もう一度お試しください。',
  'errors.unauthorized': 'ウィンドウを閉じて、スタートメニューの「Vaultwarden MCP Broker」を開いてください。',
  'errors.badToken':
    'サインイン用のリンクの有効期限が切れました。リンクは30秒間のみ、1回だけ使えます。ウィンドウを閉じて、スタートメニューの「Vaultwarden MCP Broker」を開いてください。',
  'errors.generic': 'うまくいきませんでした。もう一度お試しください。エラーが続く場合は、下のサポート用の詳細をコピーしてください。',
  'errors.form.serverRequired': '保管庫のアドレスを入力してください',
  'errors.form.serverInvalid': 'サーバーのアドレスが正しくありません',
  'errors.form.serverHttps': 'サーバーのアドレスは https:// で始まる必要があります',
  'errors.form.emailRequired': 'メールアドレスを入力してください',
  'errors.form.emailInvalid': 'メールアドレスが正しくありません',
} satisfies Dict;
