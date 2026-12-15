import type { Dict } from '../../index';

export default {
  'settings.title': 'การตั้งค่า',
  'settings.byAgentNotice': 'หน้าต่างนี้ถูกเปิดโดยกระบวนการของเอเจนต์ จึงเปลี่ยนการป้องกันที่นี่ไม่ได้ ปิดหน้าต่างแล้วเปิด “Vaultwarden MCP Broker” จากเมนูเริ่ม',

  'settings.vault.title': 'คลังรหัสผ่าน',
  'settings.vault.description': 'แหล่งที่โบรกเกอร์ดึงรหัสผ่านและโทเค็นให้เอเจนต์',
  'settings.vault.serverLabel': 'ที่อยู่ของคลังรหัสผ่าน',
  'settings.vault.serverHint': 'ตัวอย่างเช่น https://vault.example.com',
  'settings.vault.serverHelpLabel': 'ดูที่อยู่ของคลังรหัสผ่านได้ที่ไหน',
  'settings.vault.serverHelp': 'ผู้ดูแลระบบของคุณให้ที่อยู่ไว้ หรืออยู่ในคำเชิญเข้าคลังรหัสผ่าน หากไม่มี ให้ถามผู้ดูแลระบบ',
  'settings.vault.emailLabel': 'อีเมลของบัญชี',
  'settings.vault.lockFirst':
    'หากต้องการเปลี่ยนที่อยู่หรืออีเมล ให้ล็อกคลังรหัสผ่านก่อน โบรกเกอร์จะลืมรหัสผ่าน เอเจนต์จึงใช้รายการไม่ได้จนกว่าคุณจะป้อนรหัสผ่านอีกครั้ง',
  'settings.vault.lockNow': 'ล็อกทันที',
  'settings.vault.save': 'บันทึก',
  'settings.vault.saved': 'บันทึกคลังรหัสผ่านแล้ว หากต้องการใช้งาน ให้ปลดล็อกในหน้าหลัก',
  'settings.vault.locked': 'คลังรหัสผ่านถูกล็อก หากต้องการดำเนินการต่อ ให้ป้อนรหัสผ่านของคลังในหน้าหลัก',
  'settings.vault.changeTitle': 'รหัสผ่านของคุณจะถูกส่งไปยังที่อยู่อื่น',
  'settings.vault.changeConfirm': 'เปลี่ยนที่อยู่',
  'settings.vault.changeBody':
    'คุณกำลังเปลี่ยนที่อยู่ของคลังรหัสผ่าน รหัสผ่านของคลังจะถูกส่งไปที่ “{newServer}” แทน “{oldServer}” ดำเนินการต่อเฉพาะเมื่อผู้ดูแลระบบให้ที่อยู่นี้แก่คุณ',

  'settings.protection.title': 'รหัสผ่านและการป้องกัน',
  'settings.protection.description': 'ระยะเวลาที่โบรกเกอร์ไม่ขอรหัสผ่านจากคุณ และเมื่อใดที่เอเจนต์ต้องได้รับอนุญาตจากคุณ',
  'settings.protection.retentionLabel': 'ระยะเวลาจำรหัสผ่านเริ่มต้น',
  'settings.protection.askLabel': 'ถามเมื่อใช้รายการครั้งแรก',
  'settings.protection.askHint':
    'โบรกเกอร์จะถามคุณก่อนที่เอเจนต์ใช้รายการเป็นครั้งแรก สำหรับเว็บไซต์ที่ที่อยู่ตรงกับที่อยู่ของรายการ โบรกเกอร์จะไม่ถาม เพราะรหัสผ่านถูกส่งไปยังที่อยู่นั้นเท่านั้น',
  'settings.protection.bindLabel': 'ผูกกับที่อยู่ของรายการ',
  'settings.protection.bindHint': 'รหัสผ่านถูกส่งผ่านเครือข่ายไปยังเว็บไซต์ที่ระบุไว้ในรายการเท่านั้น',
  'settings.protection.idleLabel': 'ล็อกเมื่อไม่มีการใช้งาน',
  'settings.protection.idleHint': 'คลังรหัสผ่านจะล็อกหากเอเจนต์ไม่ได้ใช้รายการใดเลยตลอดเวลาที่เลือก',
  'settings.protection.policyInvalid': 'ไฟล์ข้อจำกัดของผู้ดูแลระบบเสียหาย ตอนนี้ใช้ได้เฉพาะ “จนกว่าฉันจะรีสตาร์ตคอมพิวเตอร์”',
  'settings.unattended.title': 'โหมดไม่มีผู้ดูแล',
  'settings.unattended.description': 'สำหรับคอมพิวเตอร์ที่เอเจนต์ทำงานโดยไม่มีใครอยู่หน้าจอ: เอเจนต์ได้รับรหัสผ่านและโทเค็นโดยไม่ถามคุณ',
  'settings.unattended.stateOff': 'การถามเปิดอยู่: คุณตอบทุกคำขอ',
  'settings.unattended.stateOn': 'โหมดไม่มีผู้ดูแลเปิดอยู่: เอเจนต์ได้รับข้อมูลลับโดยไม่ถามคุณ',
  'settings.unattended.endsAt': 'จะสิ้นสุด {time} แล้วการถามจะกลับมาเอง',
  'settings.unattended.endsNever': 'เปิดอยู่จนกว่าคุณจะปิด',
  'settings.unattended.risk':
    'เอเจนต์ทุกตัว และทุกสิ่งที่เอเจนต์อ่าน (หน้าเว็บ ไฟล์ ข้อความ: prompt injection) สามารถดึงข้อมูลลับทั้งหมดในคลังได้ คุณจะเห็นได้ภายหลังจากบันทึกกิจกรรมเท่านั้น สิ่งที่ยังคงอยู่: คลังต้องปลดล็อกอยู่ รายการต้องมีอยู่จริง รายการที่มีที่อยู่จะถูกส่งไปยังที่อยู่เหล่านั้นเท่านั้น และรหัสผ่านยังถูกซ่อนในผลลัพธ์ที่เอเจนต์เห็น',
  'settings.unattended.durationLabel': 'นานเท่าไร',
  'settings.unattended.duration.1h': '1 ชั่วโมง',
  'settings.unattended.duration.24h': '24 ชั่วโมง',
  'settings.unattended.duration.7d': '7 วัน',
  'settings.unattended.duration.forever': 'จนกว่าฉันจะปิด',
  'settings.unattended.turnOn': 'เปิดโหมดไม่มีผู้ดูแล…',
  'settings.unattended.turnOff': 'เปิดการถามอีกครั้ง',
  'settings.unattended.turnedOff': 'เปิดการถามอีกครั้งแล้ว',
  'settings.unattended.turnedOn': 'เปิดโหมดไม่มีผู้ดูแลแล้ว',

  'settings.signal.title': 'สัญญาณแจ้งคำขอใหม่',
  'settings.signal.description':
    'หากปิดหน้าต่างอยู่ โบรกเกอร์จะแสดงการแจ้งเตือนของ Windows “เอเจนต์กำลังรอคำตอบจากคุณ” เอง ตรงนี้ใช้ตั้งสัญญาณขณะที่แท็บของหน้าต่างเปิดอยู่',
  'settings.signal.soundLabel': 'เสียงเมื่อมีคำขอใหม่',
  'settings.signal.soundHint': 'เสียงบี๊บสั้น ๆ สองครั้ง',
  'settings.signal.notifyLabel': 'การแจ้งเตือนของเบราว์เซอร์',
  'settings.signal.notifyHintDenied': 'เบราว์เซอร์บล็อกการแจ้งเตือนของหน้านี้ ให้อนุญาตในการตั้งค่าของเว็บไซต์',
  'settings.signal.notifyHint': 'แสดงเมื่อแท็บไม่อยู่ในมุมมอง เบราว์เซอร์จะขออนุญาต',
  'settings.signal.unsupported': 'เบราว์เซอร์นี้แสดงการแจ้งเตือนไม่ได้',
  'settings.signal.denied': 'เบราว์เซอร์ไม่อนุญาตการแจ้งเตือน ให้อนุญาตสำหรับหน้านี้ในการตั้งค่าเว็บไซต์ในแถบที่อยู่ แล้วเปิดตัวเลือกนี้อีกครั้ง',

  'settings.agents.title': 'เอเจนต์',
  'settings.agents.description': 'เอเจนต์ใดบนคอมพิวเตอร์เครื่องนี้ที่เชื่อมต่อกับโบรกเกอร์',
  'settings.wrap.title': 'ปกป้องการป้อนรหัสผ่านในเบราว์เซอร์ของเอเจนต์',
  'settings.wrap.description':
    'หากเอเจนต์ควบคุมเบราว์เซอร์ โบรกเกอร์สามารถเติมรหัสผ่านลงในหน้าเว็บเองโดยไม่แสดงให้เอเจนต์เห็น เอเจนต์จะรับการเปลี่ยนแปลงหลังรีสตาร์ต',
  'settings.updates.title': 'อัปเดต',
  'settings.updates.description':
    'เวอร์ชันใหม่ของโบรกเกอร์ลงนามโดยผู้พัฒนา และโบรกเกอร์จะไม่ติดตั้งไฟล์ที่ไม่มีลายเซ็น โดยค่าเริ่มต้นจะแจ้งเพียงว่ามีเวอร์ชันใหม่ ส่วนการติดตั้งคุณทำเอง',
  'settings.updates.policySaved': 'บันทึกวิธีอัปเดตแล้ว',

  'settings.about.title': 'เกี่ยวกับ',
  'settings.about.version': 'เวอร์ชัน',
  'settings.about.connected': 'เอเจนต์ที่เชื่อมต่อ',
  'settings.about.found': 'พบบนคอมพิวเตอร์เครื่องนี้',
  'settings.about.foundNone': 'ไม่พบ',
  'settings.about.limit': 'ขีดจำกัดของผู้ดูแลระบบ',
  'settings.about.limitDays': {
    other: 'จำรหัสผ่านได้ไม่เกิน {count} วัน',
  },
  'settings.about.limitSession': 'รหัสผ่านถูกจำไว้จนกว่าโบรกเกอร์จะเริ่มใหม่เท่านั้น',
  'settings.expert.address': 'ที่อยู่ของหน้าต่าง: {address} หน้าต่างเข้าถึงได้จากคอมพิวเตอร์เครื่องนี้เท่านั้น และเซสชันของหน้าต่างอยู่ในหน่วยความจำของแท็บ',
  'settings.expert.commands':
    'เปิดหน้าต่างจากบรรทัดคำสั่ง: {open} ดูสถานะ: {status} ล็อก: {lock}',
  'settings.expert.keyStore':
    'โบรกเกอร์ไม่ได้เก็บรหัสผ่าน แต่เก็บคีย์เข้าถึงที่เข้ารหัสไว้ในที่เก็บคีย์ที่ได้รับการป้องกันของระบบ อายุของคีย์ตั้งไว้ด้านบน',

  'settings.language.title': 'ภาษา',
  'settings.language.description': 'ภาษาของหน้าต่างนี้ ตัวเลือกจะถูกบันทึกไว้ในโบรกเกอร์ หน้าต่างอื่นจึงใช้ภาษานี้ด้วย',
  'settings.language.group': 'ภาษาของอินเทอร์เฟซ',
  'settings.language.system': 'ตามค่าเริ่มต้นของระบบ',
  'settings.language.systemNow': 'ตอนนี้คือ {language}',
  'settings.verifyUnavailable':
    'เปิดการยืนยันโดยระบบอยู่ แต่คอมพิวเตอร์เครื่องนี้ถามคุณบนหน้าจอของตัวเองไม่ได้ การเปลี่ยนแปลงที่ลดการป้องกันและคำตอบที่อนุญาตเอเจนต์จึงถูกปฏิเสธที่นี่',
  'settings.verification.title':
    'การยืนยันโดยระบบปฏิบัติการ',
  'settings.verification.description':
    'โหมดเข้มงวดแบบเลือกได้ เมื่อเปิด ระบบปฏิบัติการจะถามคุณบนหน้าจอของคอมพิวเตอร์เครื่องนี้ ก่อนที่การลงชื่อเข้าใช้ที่บันทึกไว้จะออกจากโบรกเกอร์ ก่อนที่จะลดการป้องกัน และก่อนที่จะอนุญาตเอเจนต์',
  'settings.verification.label':
    'ถามฉันบนหน้าจอ',
  'settings.verification.hint':
    'ปิดไว้เป็นค่าเริ่มต้น: โบรกเกอร์เชื่อใจคนที่ลงชื่อเข้าใช้คอมพิวเตอร์เครื่องนี้ ระบบจะถามด้วย PIN ลายนิ้วมือ หรือรหัสผ่านของบัญชี',
  'settings.verification.limits':
    'นี่เป็นการเสริมความปลอดภัยแบบเลือกได้ โปรเซสของผู้ใช้คนเดียวกันบนคอมพิวเตอร์เครื่องนี้อ่านการลงชื่อเข้าใช้ที่บันทึกไว้ได้อยู่แล้ว และขณะที่โหมดนี้ปิดอยู่ เอเจนต์ที่ทำงานในนามของคุณก็เปลี่ยนการตั้งค่าเหล่านี้ได้ด้วย บนคอมพิวเตอร์ที่มีผู้ดูแล การแยกผู้ใช้หรือใช้คอนเทนเนอร์ปกป้องได้ดีกว่า',
  'settings.verification.pinned':
    'ผู้ดูแลระบบกำหนดให้ต้องมีการยืนยันนี้ จึงปิดที่นี่ไม่ได้',
  'settings.verification.turnedOn':
    'เปิดการยืนยันโดยระบบแล้ว',
  'settings.verification.turnedOff':
    'ปิดการยืนยันโดยระบบแล้ว',
} satisfies Dict;
