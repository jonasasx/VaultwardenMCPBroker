import type { Dict } from '../../index';

export default {
  'settings.title': '設定',
  'settings.byAgentNotice': 'このウィンドウはエージェントのプロセスによって開かれたため、ここでは保護の設定を変更できません。閉じてから、スタートメニューの「Vaultwarden MCP Broker」を開いてください。',

  'settings.vault.title': '保管庫',
  'settings.vault.description': 'ブローカーがエージェント用のパスワードとトークンを取得する場所です。',
  'settings.vault.serverLabel': '保管庫のアドレス',
  'settings.vault.serverHint': '例：https://vault.example.com',
  'settings.vault.serverHelpLabel': '保管庫のアドレスはどこで確認できますか？',
  'settings.vault.serverHelp': 'アドレスは管理者から伝えられているか、保管庫への招待状に記載されています。分からない場合は、管理者にお尋ねください。',
  'settings.vault.emailLabel': 'アカウントのメールアドレス',
  'settings.vault.lockFirst':
    'アドレスやメールアドレスを変更するには、先に保管庫をロックしてください。ブローカーはパスワードを忘れるため、再入力するまでエージェントはアイテムを使えません。',
  'settings.vault.lockNow': '今すぐロック',
  'settings.vault.save': '保存',
  'settings.vault.saved': '保管庫を保存しました。使用するには、ホームでロックを解除してください。',
  'settings.vault.locked': '保管庫はロックされています。続けるには、ホームで保管庫のパスワードを入力してください。',
  'settings.vault.changeTitle': 'パスワードが別のアドレスに送信されます',
  'settings.vault.changeConfirm': 'アドレスを変更',
  'settings.vault.changeBody':
    '保管庫のアドレスを変更しようとしています。保管庫のパスワードは「{oldServer}」ではなく「{newServer}」に送信されます。管理者からこのアドレスを伝えられた場合にのみ続行してください。',

  'settings.protection.title': 'パスワードと保護',
  'settings.protection.description': 'ブローカーがパスワードを求めない期間と、エージェントにあなたの許可が必要になる場面を設定します。',
  'settings.protection.retentionLabel': 'パスワードを記憶する期間（既定）',
  'settings.protection.askLabel': 'アイテムを初めて使うときに確認',
  'settings.protection.askHint':
    'エージェントが初めてアイテムを使う前に、ブローカーが確認します。アドレスがアイテムのアドレスと一致するサイトの場合は確認しません。パスワードはそのアドレスにのみ送られます。',
  'settings.protection.bindLabel': 'アイテムのアドレスに紐付ける',
  'settings.protection.bindHint': 'パスワードは、アイテムに登録されているサイトにのみネットワーク経由で送信されます。',
  'settings.protection.idleLabel': '無操作でロック',
  'settings.protection.idleHint': '選択した時間、エージェントがアイテムを使わなかった場合に保管庫をロックします。',
  'settings.protection.policyInvalid': '管理者の制限ファイルが破損しています。現在は「コンピューターを再起動するまで」のみ選択できます。',
  'settings.unattended.title': '無人モード',
  'settings.unattended.description': '画面の前に誰もいない状態でエージェントを動かすコンピューター向けです。エージェントは確認なしでパスワードとトークンを取得します。',
  'settings.unattended.stateOff': '確認はオンです。すべてのリクエストにあなたが答えます。',
  'settings.unattended.stateOn': '無人モードがオンです。エージェントは確認なしでシークレットを取得します。',
  'settings.unattended.endsAt': '{time} に終了し、その後は確認が自動的に戻ります。',
  'settings.unattended.endsNever': 'オフにするまでオンのままです。',
  'settings.unattended.risk':
    'どのエージェントも、またエージェントが読むあらゆるもの（Webページ、ファイル、メッセージ経由のプロンプトインジェクション）も、保管庫にあるすべてのシークレットを引き出せます。後からアクティビティログで確認できるだけです。変わらないもの: 保管庫のロックが解除されていること、アイテムが存在すること、アドレスを持つアイテムはそのアドレスにのみ送られること、パスワードがエージェントに見える出力で隠されること。',
  'settings.unattended.durationLabel': '期間',
  'settings.unattended.duration.1h': '1 時間',
  'settings.unattended.duration.24h': '24 時間',
  'settings.unattended.duration.7d': '7 日間',
  'settings.unattended.duration.forever': '自分でオフにするまで',
  'settings.unattended.turnOn': '無人モードをオンにする…',
  'settings.unattended.turnOff': '確認を再開する',
  'settings.unattended.turnedOff': '確認が再開されました。',
  'settings.unattended.turnedOn': '無人モードがオンになりました。',

  'settings.signal.title': '新しいリクエストの通知',
  'settings.signal.description':
    'ウィンドウを閉じているときは、ブローカーが Windows の通知「エージェントがあなたの回答を待っています」を自動で表示します。ここでは、ウィンドウのタブを開いている間の通知を設定します。',
  'settings.signal.soundLabel': '新しいリクエストで音を鳴らす',
  'settings.signal.soundHint': '短いビープ音が2回鳴ります。',
  'settings.signal.notifyLabel': 'ブラウザー通知',
  'settings.signal.notifyHintDenied': 'ブラウザーがこのページの通知をブロックしています。サイトの設定で許可してください。',
  'settings.signal.notifyHint': 'タブが表示されていないときに表示します。ブラウザーが許可を求めます。',
  'settings.signal.unsupported': 'このブラウザーは通知を表示できません。',
  'settings.signal.denied': 'ブラウザーが通知を許可しませんでした。アドレスバーのサイト設定でこのページの通知を許可してから、もう一度オンにしてください。',

  'settings.agents.title': 'エージェント',
  'settings.agents.description': 'このコンピューター上のどのエージェントがブローカーに接続されているかを表示します。',
  'settings.wrap.title': 'エージェントのブラウザーでのパスワード入力を保護',
  'settings.wrap.description':
    'エージェントがブラウザーを操作する場合、ブローカーはエージェントに見せることなく、ページにパスワードを入力できます。変更はエージェントを再起動すると反映されます。',
  'settings.updates.title': 'アップデート',
  'settings.updates.description': 'ブローカーの新しいバージョンには開発者の署名が付いており、署名のないファイルはインストールされません。既定では、新しいバージョンが出たことを知らせるだけで、インストールはご自身で行います。',
  'settings.updates.policySaved': 'アップデート方法を保存しました。',

  'settings.about.title': 'バージョン情報',
  'settings.about.version': 'バージョン',
  'settings.about.connected': '接続中のエージェント',
  'settings.about.found': 'このコンピューターで検出',
  'settings.about.foundNone': '見つかりません',
  'settings.about.limit': '管理者による制限',
  'settings.about.limitDays': {
    other: 'パスワードを記憶できるのは最長{count}日間です',
  },
  'settings.about.limitSession': 'パスワードはブローカーが再起動するまでのみ記憶されます',
  'settings.expert.address': 'ウィンドウのアドレス：{address}。ウィンドウはこのコンピューターからのみ利用でき、そのセッションはタブのメモリ内にのみ存在します。',
  'settings.expert.commands':
    'コマンドラインからウィンドウを開く：{open}。状態：{status}。ロック：{lock}。',
  'settings.expert.keyStore':
    'ブローカーが保存するのはパスワードではなく、システムの保護された鍵ストアにある暗号化されたアクセスキーです。その有効期間は上で設定します。',

  'settings.language.title': '言語',
  'settings.language.description': 'このウィンドウの言語です。選択内容はブローカーに保存されるため、ほかのウィンドウでも同じ言語が使われます。',
  'settings.language.group': '表示言語',
  'settings.language.system': 'システムの既定',
  'settings.language.systemNow': '現在は{language}',
  'settings.verifyUnavailable':
    'システムによる確認はオンですが、このコンピューターは画面で確認できないため、ここでは保護を弱める変更と、エージェントを通す回答は拒否されます。',
  'settings.verification.title':
    'オペレーティングシステムによる確認',
  'settings.verification.description':
    '任意の厳格モードです。オンにすると、保存済みのサインインがブローカーの外へ出る前、保護を弱める前、エージェントを通す前に、オペレーティングシステムがこのコンピューターの画面で確認します。',
  'settings.verification.label':
    '画面で確認する',
  'settings.verification.hint':
    '既定ではオフです。ブローカーは、このコンピューターにサインインしている人を信頼します。システムは PIN、指紋、またはアカウントのパスワードで確認します。',
  'settings.verification.limits':
    'これは任意の追加対策です。このコンピューター上の同じユーザーのプロセスは、保存済みのサインインをいずれにせよ読み取れます。また、このモードがオフの間は、あなたの権限で動くエージェントもこれらの設定を変更できます。管理されたコンピューターでは、ユーザーを分けるかコンテナーを使うほうが安全です。',
  'settings.verification.pinned':
    '管理者がこの確認を必須にしているため、ここではオフにできません。',
  'settings.verification.turnedOn':
    'システムによる確認をオンにしました。',
  'settings.verification.turnedOff':
    'システムによる確認をオフにしました。',
} satisfies Dict;
