import type { Dict } from '../../index';

export default {
  // Home page
  'home.title': 'หน้าหลัก',
  'home.pending.title': 'รอการตัดสินใจจากคุณ',
  'home.pending.emptyTitle': 'ไม่มีอะไรรอคำตอบ',
  'home.pending.emptyText': 'เมื่อเอเจนต์ต้องใช้รายการจากคลังรหัสผ่าน คำขอจะปรากฏที่นี่และหน้าต่างจะเปิดขึ้นเอง',
  'home.recent.title': 'กิจกรรมล่าสุด',
  'home.recent.viewAll': 'บันทึกทั้งหมด',
  'home.recent.emptyTitle': 'ยังไม่มีอะไรเกิดขึ้น',
  'home.recent.emptyText': 'คำขอใช้รายการจากเอเจนต์และคำตอบของคุณจะปรากฏที่นี่',

  // Status card: unlocked
  'home.status.until.date': 'ถึง {date}',
  'home.status.until.restart': 'จนกว่าโบรกเกอร์จะเริ่มใหม่',
  'home.status.unlockedTitle': 'ปลดล็อกคลังรหัสผ่านแล้ว {until}',
  'home.status.unlockedNote': 'เรียบร้อย: คลังรหัสผ่านปลดล็อกอยู่ {until} หลังจากนั้นโบรกเกอร์จะขอรหัสผ่านของคลังอีกครั้ง',
  'home.status.agentsOnline': { other: 'เชื่อมต่อเอเจนต์อยู่ {count} ตัว' },
  'home.status.noAgents': 'ขณะนี้ไม่มีเอเจนต์ที่เชื่อมต่ออยู่',
  'home.status.lockNow': 'ล็อกทันที',
  'home.status.shorten': 'ลดระยะเวลา',
  'home.status.weakened': 'ลดการป้องกันแล้ว',
  'home.status.weakenedSentence': '{parts}',
  'home.status.weakenedNoAsk': 'โบรกเกอร์ไม่ถามคุณเมื่อเอเจนต์ใช้รายการเป็นครั้งแรก',
  'home.status.weakenedAnyHost': 'ส่งรหัสผ่านไปยังที่อยู่ใดก็ได้ ไม่ใช่เฉพาะที่อยู่ของรายการ',
  'home.status.weakenedFix': 'เปิดการป้องกันในการตั้งค่า',

  // Status card: locked
  'home.status.restoring': 'กำลังกู้คืนการเข้าถึงคลังรหัสผ่าน…',
  'home.status.needPassword': 'ต้องใช้รหัสผ่านของคลัง',
  'home.status.lockedLead': 'คลังรหัสผ่านถูกล็อก เอเจนต์ใช้รายการไม่ได้ และคำขอของเอเจนต์จะถูกปฏิเสธ',
  'home.status.restoringDetail': 'โบรกเกอร์กำลังตรวจสอบการลงชื่อเข้าใช้ที่บันทึกไว้กับเซิร์ฟเวอร์ ใช้เวลาไม่กี่วินาที',
  'home.status.agentStopped': 'เอเจนต์หยุดทำงาน',
  'home.status.agentStoppedItem': '{agent} ไม่ได้รับรหัสผ่านของ “{item}” เพราะคลังรหัสผ่านถูกล็อก',
  'home.status.agentStoppedNoItem': '{agent} ไม่ได้รับรหัสผ่าน เพราะคลังรหัสผ่านถูกล็อก',
  'home.status.agentStoppedHint': 'ป้อนรหัสผ่านของคลัง แล้วให้เอเจนต์ลองอีกครั้ง',

  // Dialog: shorten the retention period
  'home.term.title': 'ลดระยะเวลาที่จำรหัสผ่าน',
  'home.term.current': 'รหัสผ่านถูกจำไว้ {until} ที่นี่ลดระยะเวลาได้อย่างเดียว หากต้องการเพิ่ม ให้ล็อกคลังรหัสผ่านแล้วป้อนรหัสผ่านอีกครั้ง โดยเลือกระยะเวลาใหม่ได้ที่นั่น',
  'home.term.label': 'จำรหัสผ่านไม่เกิน (นับจากครั้งล่าสุดที่คุณป้อน)',
  'home.term.memoryOnly': 'รหัสผ่านถูกจำไว้จนกว่าโบรกเกอร์จะเริ่มใหม่เท่านั้น ไม่มีระยะเวลาที่สั้นกว่านี้',
  'home.term.lockAndRelogin': 'ล็อกแล้วป้อนรหัสผ่านอีกครั้ง',
  'home.term.cancel': 'ยกเลิก',
  'home.lockConfirm.title': 'ล็อกคลังรหัสผ่านหรือไม่',
  'home.lockConfirm.confirm': 'ล็อก',
  'home.lockConfirm.text': 'เอเจนต์จะใช้รายการไม่ได้จนกว่าคุณจะป้อนรหัสผ่านของคลังอีกครั้ง และเลือกระยะเวลาใหม่ได้ที่นั่นเช่นกัน',

  // Agents list (home, wizard, settings)
  'home.agents.restartHint': 'หากเอเจนต์ทำงานอยู่แล้ว ให้ปิดแล้วเปิดใหม่ จึงจะเห็นโบรกเกอร์',
  'home.agents.state.connected': 'เชื่อมต่อแล้ว',
  'home.agents.state.notConnected': 'พบแล้ว ยังไม่ได้เชื่อมต่อ',
  'home.agents.state.repair': 'ต้องซ่อมแซมการเชื่อมต่อ',
  'home.agents.state.notInstalled': 'ไม่พบ',
  'home.agents.state.manual': 'ต้องทำเองหนึ่งขั้นตอน',
  'home.agents.state.unavailable': 'ใช้งานไม่ได้',
  'home.agents.foundRestart': 'พบแล้ว ให้รีสตาร์ตเอเจนต์',
  'home.agents.connect': 'เชื่อมต่อ',
  'home.agents.repair': 'ซ่อมแซมการเชื่อมต่อ',
  'home.agents.disconnect': 'ยกเลิกการเชื่อมต่อ',
  'home.agents.hubNote': 'สถานะมาจากรายการการเชื่อมต่อของ Agent Hub บนคอมพิวเตอร์เครื่องนี้ ลบการเชื่อมต่อได้ใน Agent Hub เท่านั้น',
  'home.agents.copyConfig': 'คัดลอกการกำหนดค่า',
  'home.agents.copied': 'คัดลอกแล้ว',
  'home.agents.copyFailed': 'คัดลอกไม่สำเร็จ เลือกข้อความแล้วคัดลอกเอง',

  // Protection of the agent's browser
  'home.wrap.emptyTitle': 'ไม่พบเครื่องมือที่เหมาะสม',
  'home.wrap.expertIntro': 'คำสั่งที่โบรกเกอร์ห่อหุ้มไว้:',
} satisfies Dict;
