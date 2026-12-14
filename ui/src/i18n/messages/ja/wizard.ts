import type { Dict } from '../../index';

export default {
  'wizard.title': 'ブローカーを接続',
  'wizard.intro': 'ブローカーを使うと、エージェントはパスワードの値を見ることなく、保管庫のパスワードを利用できます。セットアップは数分で完了します。',
  'wizard.stepsLabel': 'セットアップの手順',
  'wizard.step.vault': '保管庫とパスワード',
  'wizard.step.agents': 'エージェント',
  'wizard.stepAnnounce': 'ステップ{step}/{total}：{name}',

  'wizard.vault.title': 'パスワード保管庫にサインイン',
  'wizard.vault.text': 'パスワードの保管場所を指定し、保管庫のパスワードを入力してください。ブローカーはパスワードを送信する前にアドレスを確認します。',
  'wizard.vault.submit': '保管庫にサインイン',

  'wizard.agents.title': 'エージェントを接続',
  'wizard.agents.text': 'ブローカーがこのコンピューターで見つけたエージェントです。接続したエージェントは、ブローカー経由で保管庫のアイテムを利用できます。',
  'wizard.agents.unlockedDefault': '保管庫のロックは解除されています。',
  'wizard.agents.noValues': 'パスワードがエージェントに表示されることはありません。ブローカー自身が入力します。',

  'wizard.check.title': '動作を確認',
  'wizard.check.restart': 'エージェントを再起動してください。一度閉じてから開き直します。再起動するまで、エージェントはブローカーを認識しません。',
  'wizard.check.ask': '保管庫のパスワードを使う作業をエージェントに頼んでみてください。例：「サイトを開いて、保管庫にある私のアイテムでサインインして。」',
  'wizard.check.approve': 'ここ、ホームページにリクエストが表示されます。エージェントが何をしようとしているかを確認して、「今回のみ許可」をクリックしてください。',
  'wizard.done': 'ホームに移動',
} satisfies Dict;
