import type { Dict } from '../../index';

export default {
  'unlock.submit': 'ロック解除',
  'unlock.checking': 'アドレスを確認しています…',
  'unlock.wait': '{seconds}秒お待ちください',

  // Validation and flow messages
  'unlock.validate.passwordEmpty': '保管庫のパスワードを入力してください',
  'unlock.validate.codeEmpty': '確認コードを入力してください',
  'unlock.validate.codeDigits': 'コードは数字のみです',
  'unlock.codeLimit': 'コードを3回間違えました。保管庫のパスワードをもう一度入力すると、ブローカーが新しいコードを要求します。',

  // Second step: verification code
  'unlock.twofactor.title': '確認コード',
  'unlock.twofactor.why': '保管庫が、ご本人であることの再確認を求めています。これはブローカーではなく、あなたのアカウントを守るためのものです。パスワードをもう一度入力する必要はありません。',
  'unlock.twofactor.authenticatorHelp': 'スマートフォンの認証アプリを開き、この保管庫の6桁のコードを入力してください。',
  'unlock.twofactor.emailHelp': '保管庫からメールでコードが送られます。「メールでコードを送信」をクリックし、届いたコードを下に入力してください。',
  'unlock.twofactor.methodLabel': '確認方法',
  'unlock.twofactor.methodApp': '認証アプリ',
  'unlock.twofactor.methodEmail': 'メールでコード',
  'unlock.twofactor.sendEmail': 'メールでコードを送信',
  'unlock.twofactor.resendEmail': 'コードを再送信',
  'unlock.twofactor.emailSent': 'コードを送信しました。メールをご確認ください。',
  'unlock.twofactor.attempt': '{max}回中{attempt}回目の試行です。',
  'unlock.twofactor.codeLabel': 'コード',
  'unlock.twofactor.codePlaceholder': '123456',
  'unlock.twofactor.back': 'パスワードに戻る',
  'unlock.twofactor.confirm': '確認',

  // Errors with a next step
  'unlock.unsupported.hint': '対処方法：ブラウザーで保管庫にサインインし、アカウント設定を開いて、認証アプリのコードまたはメールのコードをオンにしてから、ここに戻ってください。',
  'unlock.newDevice.hint': '対処方法：保管庫から届いたメールを開いて新しいデバイスを承認し、もう一度「{submit}」をクリックしてください。',

  // Connect mode (setup wizard)
  'unlock.server.label': '保管庫のアドレス',
  'unlock.server.hintSuggested': 'このアドレスは管理者から提示されたものです。別のアドレスを受け取っている場合は置き換えてください。',
  'unlock.server.hintExample': '例：https://vault.example.com',
  'unlock.server.placeholder': 'https://vault.example.com',
  'unlock.server.helpLabel': 'どこで確認できますか？',
  'unlock.server.help': 'パスワード保管庫のアドレスは管理者から伝えられているか、招待状に記載されています。通常は https://vault.example.com のような形式です。アドレスが分からない場合は、管理者にお尋ねください。',
  'unlock.server.invalid': 'アドレスが正しくありません',
  'unlock.server.checkFailed': 'アドレスを確認できませんでした',
  'unlock.server.continueAnyway': 'このまま続行',
  'unlock.email.label': 'アカウントのメールアドレス',
  'unlock.email.hint': '保管庫へのサインインに使っているものです。',
  'unlock.email.placeholder': 'name@example.com',

  // Password step
  'unlock.password.label': '保管庫のパスワード',
  'unlock.password.forgotLabel': 'パスワードを忘れましたか？',
  'unlock.password.forgot': 'ブローカーはパスワードを知らず、復元もできません。保管庫の管理者に問い合わせてください。アクセスのリセットを手伝ってもらえます。',
  'unlock.password.safeLabel': 'ここでパスワードを入力しても安全なのはなぜですか？',
  'unlock.password.safe': 'このページはブローカー自身がお使いのコンピューター上で開いており、ネットワークからはアクセスできません。パスワードは保管庫のサーバーにのみ送られ、ウィンドウにもログにも、どこにも保存されません。',

  // Confirmation of a changed server
  'unlock.confirmServer.title': 'パスワードが別のアドレスに送信されます',
  'unlock.confirmServer.confirm': '新しいアドレスにパスワードを送信',
  'unlock.confirmServer.cancel': 'キャンセル',
  'unlock.confirmServer.text': '保管庫のアドレスを変更しようとしています。保管庫のパスワードは「{saved}」ではなく「{url}」に送信されます。管理者からこのアドレスを伝えられた場合にのみ続行してください。',
} satisfies Dict;
