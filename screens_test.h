#pragma once
// Opens the real window on a made-up computer, uses it, and saves a picture of every page.
#include "fixture.h"
#include "ai.h"
#include "notes.h"
#include <QDebug>
#include <QImage>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSettings>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>

// The approved drawing: tile, second computer, its screen and the pointer, on its own 108 by 108 grid.
static bool iconDrawn(int size){
 const QImage image=QGuiApplication::windowIcon().pixmap(size,size).toImage();
 if(image.isNull()||image.width()<size)return false;
 const auto at=[&](double x,double y){return image.pixelColor(int(x*image.width()/108),int(y*image.height()/108)).name();};
 return at(20,25)=="#0e4a54"&&at(40,30)=="#f4fbfa"&&at(48,30)=="#0b3840"&&at(66.7,34.3)=="#ffc04d"&&image.pixelColor(0,0).alpha()==0;
}
static int iconTest(){
 const bool named=QGuiApplication::desktopFileName()=="com.goreecloud.commander";
 const bool small=iconDrawn(48),large=iconDrawn(256);
 qInfo()<<"desktop name, icon at 48 and 256"<<named<<small<<large;
 return named&&small&&large?0:30;
}

static QStringList screenFaults;
static void onMessage(QtMsgType type,const QMessageLogContext&,const QString &text){
 if(type!=QtDebugMsg&&type!=QtInfoMsg&&!text.contains("propagateSizeHints")&&!text.contains("does not support"))screenFaults<<text;
 fprintf(stderr,"%s\n",qPrintable(text));
}
static QQuickItem *named(QQuickItem *in,const QString &name){
 if(in->objectName()==name&&in->isVisible())return in;
 for(auto *c:in->childItems())if(auto *f=named(c,name))return f;
 return nullptr;
}
static bool press(QQuickWindow *w,const QString &name){
 auto *item=named(w->contentItem(),name);
 if(!item||!item->isEnabled())return false;
 QTest::qWait(80);item->forceActiveFocus(Qt::TabFocusReason);QTest::keyClick(w,Qt::Key_Space);QTest::qWait(60);
 return true;
}
static QObject *guideOf=nullptr,*tallyOf=nullptr,*tallyKept=nullptr,*choicesOf=nullptr,*lookOf=nullptr;
static bool fresh=false;
static QString text(QQuickWindow *w,const QString &name){auto *i=named(w->contentItem(),name);return i?i->property("text").toString():QString("(missing)");}
static void type(QQuickWindow *w,const QString &name,const QString &words){auto *i=named(w->contentItem(),name);if(!i){screenFaults<<"no field "+name;return;}i->forceActiveFocus();QTest::qWait(30);i->setProperty("text",words);QTest::qWait(30);}
static void go(QQuickWindow *w,const QString &name){QTest::qWait(120);if(!press(w,name))screenFaults<<"could not press "+name;}
// Text that is drawn outside the window, or cut off without dots, is a fault.
static void outside(QQuickItem *item,QQuickWindow *w,const QString &page,bool clipped=false){
 if(!item->isVisible()||item->opacity()==0)return;
 clipped=clipped||item->clip();
 if(QByteArray(item->metaObject()->className()).startsWith("Words")&&!item->property("text").toString().isEmpty()){
  if(item->property("color").value<QColor>()==QColor(Qt::black))screenFaults<<page+": text without a color of its own: "+item->property("text").toString();
  const QRectF r=item->mapRectToScene(QRectF(0,0,item->width(),item->height()));
  if(r.left()<-1||r.right()>w->width()+1||(!clipped&&r.bottom()>w->height()+1))screenFaults<<page+": outside the window: "+item->property("text").toString();
  if(item->property("elide").toInt()==Qt::ElideNone&&item->property("wrapMode").toInt()==0&&item->parentItem()&&item->property("contentWidth").toReal()>item->width()+1)screenFaults<<page+": cut off: "+item->property("text").toString();
 }
 for(auto *c:item->childItems())outside(c,w,page,clipped);
}
static int screensTest(const QString &folder){
 qputenv("TZ","America/Chicago");tzset();
 QStandardPaths::setTestModeEnabled(true);
 QTemporaryDir settings;QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,settings.path());
 qInstallMessageHandler(onMessage);
 QDir().mkpath(folder);
 const auto need=[](bool good,const char *what){if(!good)screenFaults<<QString("not as it should be: ")+what;};
 const auto with=[&](const QString &root,bool empty,const std::function<void(Owner&,QQuickWindow*,QObject*,std::function<void(const char*)>)> &use){
  Owner owner(fixture::computer(root,empty));owner.setNow(fixture::now());owner.setLink(empty?"none":"up");owner.refresh();
  owner.programsHere=[empty]{return !empty;};owner.accepted=[](const QString&,const QString&){return true;};
  Notes notes(&owner);notes.desktop=[](const QString&,const QString&,bool){};notes.sender=[](const QStringList&,std::function<void(int)> done){done(0);};notes.lookForSender("/usr/bin/true");
  Ai ai;QHash<QString,QByteArray> safe;
  ai.store.put=[&](QString w,QByteArray s,std::function<void(bool)> d){safe[w]=s;d(true);};ai.store.get=[&](QString w,std::function<void(QByteArray)> d){d(safe.value(w));};ai.store.drop=[&](QString w,std::function<void(bool)> d){safe.remove(w);d(true);};
  ai.ask=[](const QUrl&,const QByteArray &s,std::function<void(int)> d){d(s=="made-up"?200:401);};
  QQmlApplicationEngine engine;engine.rootContext()->setContextProperty("owner",&owner);
  engine.rootContext()->setContextProperty("notes",&notes);engine.rootContext()->setContextProperty("ai",&ai);
  auto facts=about();facts["revision"]="0000000";facts["date"]="January 1, 2027";engine.rootContext()->setContextProperty("about",facts);
  engine.loadFromModule("GoreeCloud.Commander","Main");
  if(engine.rootObjects().isEmpty()){screenFaults<<"the window did not open";return;}
  auto *w=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
  auto *look=engine.singletonInstance<QObject*>("GoreeCloud.Commander","Look");
  if(!w||!look){screenFaults<<"no window or no look";return;}
  look->setProperty("dark",false);look->setProperty("still",true);
  auto *choices=engine.singletonInstance<QObject*>("GoreeCloud.Commander","Choices");auto *tally=engine.singletonInstance<QObject*>("GoreeCloud.Commander","Tally");
  if(!choices||!tally){screenFaults<<"no choices or no tally";return;}
  guideOf=choices->property("guide").value<QObject*>();tallyOf=tally;tallyKept=tally->property("kept").value<QObject*>();choicesOf=choices;lookOf=look;
  if(!fresh){guideOf->setProperty("done",true);guideOf->setProperty("tips",false);}
  const auto shot=[&,w](const char *name){QTest::qWait(150);outside(w->contentItem(),w,name);if(!w->grabWindow().save(folder+'/'+name+".png"))screenFaults<<QString("no picture of ")+name;};
  use(owner,w,look,shot);
 };
 QTemporaryDir one,two,three;
 with(one.path(),false,[&](Owner &owner,QQuickWindow *w,QObject *look,auto shot){
  need(look->property("covered").toBool(),"details start covered");
  shot("access-covered");
  QMetaObject::invokeMethod(look,"choose",Q_ARG(QVariant,"session"));shot("access");
  look->setProperty("dark",true);shot("access-dark");look->setProperty("dark",false);
  need(press(w,"endAsk"),"end can be asked for by keyboard");shot("ending");
  need(owner.permissions().size()==8,"asking alone ends nothing");
  go(w,"go-run");shot("running");look->setProperty("dark",true);shot("running-dark");look->setProperty("dark",false);
  go(w,"go-receipts");shot("receipts");look->setProperty("dark",true);shot("receipts-dark");look->setProperty("dark",false);
  go(w,"go-settings");shot("settings");
  need(press(w,"shots-cover")&&look->property("covered").toBool(),"covering works at once");shot("settings-covered");
  go(w,"go-run");shot("running-covered");
  QMetaObject::invokeMethod(look,"choose",Q_ARG(QVariant,"session"));
  go(w,"go-access");owner.setLink("down");shot("link-down");owner.setLink("up");
  w->resize(420,800);shot("small-access");need(press(w,"row-home-server"),"a permission opens in a small window");shot("small-detail");need(press(w,"back"),"and closes there");go(w,"go-run");shot("small-running");go(w,"go-receipts");shot("small-receipts");go(w,"go-settings");shot("small-settings");go(w,"set-shots");shot("small-shots");w->resize(1280,800);
  w->resize(900,640);go(w,"go-access");shot("middle-access");need(press(w,"row-approval-trial"),"a permission opens");shot("middle-detail");need(press(w,"back"),"and closes");go(w,"go-receipts");shot("middle-receipts");w->resize(1280,800);
  go(w,"go-run");need(press(w,"stopOne")&&owner.running()[0].toMap()["stopping"].toBool(),"stopping one command");shot("stopping");
  go(w,"go-access");press(w,"endAsk");need(press(w,"endNow")&&owner.permissions().size()==7,"ending one permission");shot("one-less");
  need(press(w,"stopAll")&&owner.stopped(),"stopping everything");shot("stopped");
  w->resize(420,800);shot("small-stopped");w->resize(1280,800);
  owner.authorize=[](std::function<void(bool)> done){done(false);};press(w,"turnOn");need(owner.stopped(),"no password, no access");shot("still-stopped");
  owner.authorize=[](std::function<void(bool)> done){done(true);};press(w,"turnOn");need(!owner.stopped(),"access is on again");
 });
 with(two.path(),true,[&](Owner&,QQuickWindow *w,QObject*,auto shot){shot("empty");need(press(w,"emptyGuide")&&!guideOf->property("done").toBool(),"the guide can be opened from an empty start");go(w,"guideNext");shot("guide-missing");guideOf->setProperty("done",true);});
 // The first start: the guide, then the tips.
 QTemporaryDir four,five,six,seven;
 QSettings().clear();fresh=true;
 with(four.path(),false,[&](Owner &owner,QQuickWindow *w,QObject *look,auto shot){
  need(!guideOf->property("done").toBool()&&named(w->contentItem(),"guideNext"),"the guide starts by itself");shot("guide-1");
  need(tallyKept->property("opened").toInt()==0,"nothing is counted before the guide says so");
  QTest::keyClick(w,Qt::Key_2,Qt::ControlModifier);QTest::qWait(60);need(named(w->contentItem(),"guideNext")!=nullptr,"shortcuts wait until the guide is done");
  go(w,"guideNext");shot("guide-2");look->setProperty("dark",true);shot("guide-2-dark");look->setProperty("dark",false);need(press(w,"howMerge"),"how to make the key");shot("guide-2-how");
  go(w,"guideNext");shot("guide-3");need(press(w,"guideCount")&&!tallyOf->property("on").toBool(),"counting can be switched off before it starts");need(press(w,"guideCount"),"and on");
  w->resize(420,800);shot("guide-3-small");w->resize(360,560);shot("guide-3-tiny");w->resize(820,620);shot("guide-3-middle");w->resize(1280,800);
  need(guideOf->property("step").toInt()==2,"the step is remembered");go(w,"guideBack");need(guideOf->property("step").toInt()==1,"back");go(w,"guideNext");
  go(w,"guideNext");shot("guide-4");need(text(w,"guideNext")=="Open Commander","the last step");const auto before=owner.permissions();go(w,"guideNext");
  need(guideOf->property("done").toBool()&&owner.permissions()==before,"the guide ends and changed nothing");need(tallyKept->property("opened").toInt()==1,"now it counts");
  QTest::qWait(500);shot("tip-1");look->setProperty("dark",true);shot("tip-1-dark");look->setProperty("dark",false);
  w->resize(420,800);QTest::qWait(400);shot("tip-1-small");w->resize(1280,800);QTest::qWait(400);
  go(w,"tipNext");QTest::qWait(500);shot("tip-2");go(w,"tipNext");QTest::qWait(500);shot("tip-3");need(w->property("place")=="run","the tip goes to its page");go(w,"tipNext");QTest::qWait(500);shot("tip-4");need(text(w,"tipNext")=="Got it","the last tip");go(w,"tipNext");QTest::qWait(500);
  need(!named(w->contentItem(),"tip")&&guideOf->property("seen").toString().split(',').size()==4,"the tips are over");
  go(w,"go-settings");go(w,"set-support");shot("set-support");need(press(w,"tipsAgain"),"the tips again");QTest::qWait(600);need(named(w->contentItem(),"tip")!=nullptr,"and they are back");go(w,"tipStop");QTest::qWait(400);need(!named(w->contentItem(),"tip")&&!guideOf->property("tips").toBool(),"no more tips");
  go(w,"go-settings");go(w,"set-support");need(press(w,"guideAgain")&&named(w->contentItem(),"guideSkip"),"the guide again");go(w,"guideSkip");need(guideOf->property("done").toBool()&&owner.permissions()==before,"skipping it changes nothing");
 });
 fresh=false;
 // Giving access.
 with(five.path(),false,[&](Owner &owner,QQuickWindow *w,QObject *look,auto shot){
  QMetaObject::invokeMethod(look,"choose",Q_ARG(QVariant,"session"));
  QDir().mkpath(five.path()+"/garden-notes/secrets");for(int i=0;i<48;++i)fixture::write(five.path()+"/garden-notes/"+QString::number(i)+".txt","x");fixture::write(five.path()+"/garden-notes/a.key","x");
  int asked=0;bool yes=false;owner.authorize=[&](std::function<void(bool)> done){++asked;done(yes);};
  go(w,"giveAccess");shot("give-1");go(w,"giveNext");shot("give-2-empty");need(!named(w->contentItem(),"giveNext")->isEnabled(),"without a folder there is no next step");
  auto *page=named(w->contentItem(),"body")->property("item").value<QQuickItem*>();
  QMetaObject::invokeMethod(page,"choose",Q_ARG(QVariant,QUrl::fromLocalFile(five.path()+"/config")));shot("give-2-refused");need(!named(w->contentItem(),"giveNext")->isEnabled(),"a refused folder stops here");
  QMetaObject::invokeMethod(page,"choose",Q_ARG(QVariant,QUrl::fromLocalFile(five.path()+"/garden-notes")));shot("give-2");look->setProperty("dark",true);shot("give-2-dark");look->setProperty("dark",false);
  need(press(w,"give-nobody")&&page->property("who")=="nobody"&&press(w,"give-phone")&&press(w,"give-days-30")&&page->property("days").toInt()==30&&press(w,"give-days-7"),"who and how long");
  w->resize(420,800);shot("give-2-small");w->resize(1280,800);
  go(w,"giveNext");shot("give-3");need(named(w->contentItem(),"fact-Also needed")!=nullptr,"that Mesh has to allow it too is said before it is given");w->resize(420,800);shot("give-3-small");w->resize(1280,800);need(asked==0&&owner.permissions().size()==8,"nothing is given yet");
  go(w,"giveNext");need(asked==1&&owner.permissions().size()==8&&!owner.notice().isEmpty(),"without the password nothing is given");shot("give-no-password");owner.dismissNotice();
  yes=true;go(w,"giveNext");QTest::qWait(100);need(owner.permissions().size()==9&&w->property("place")=="access","with it, one is given");shot("given");need(text(w,"news").contains("Mesh still has to let it through"),"and afterwards");need(tallyKept->property("given").toInt()==1,"and counted");go(w,"newsOk");
  for(const QString what:{"read","look","run"}){go(w,"giveAccess");page=named(w->contentItem(),"body")->property("item").value<QQuickItem*>();go(w,"give-"+what);QMetaObject::invokeMethod(page,"choose",Q_ARG(QVariant,QUrl::fromLocalFile(five.path()+"/garden-notes")));go(w,"giveNext");shot(("give-2-"+what).toUtf8());go(w,"giveNext");shot(("give-3-"+what).toUtf8());need((named(w->contentItem(),"fact-Also needed")!=nullptr)==(what!="read"),"but not for reading, which works at once");go(w,"giveBack");go(w,"giveBack");go(w,"giveBack");need(w->property("place")=="access","back to the list");}
  w->resize(420,800);QTest::qWait(200);need(press(w,"giveAccessSmall"),"also in a small window");shot("give-1-small");w->resize(1280,800);
 });
 // Settings.
 with(six.path(),false,[&](Owner &owner,QQuickWindow *w,QObject *look,auto shot){
  go(w,"go-settings");
  for(const QString s:{"look","notes","keys","ai","privacy","labs","support","about"}){go(w,"set-"+s);shot(("set-"+s).toUtf8());look->setProperty("dark",true);shot(("set-"+s+"-dark").toUtf8());look->setProperty("dark",false);}
  w->resize(420,800);for(const QString s:{"look","notes","keys","ai","privacy","labs","support","about"}){go(w,"setBack");go(w,"set-"+s);shot(("small-set-"+s).toUtf8());}w->resize(900,640);shot("middle-set-about");w->resize(1280,800);
  go(w,"about-news");shot("set-about-news");go(w,"aboutBack");
  type(w,"settingsSearchInput","router");shot("set-search");need(press(w,"hit-ai"),"a setting is found");type(w,"settingsSearchInput","zzzz");shot("set-search-nothing");type(w,"settingsSearchInput","");
  // The look.
  go(w,"set-look");need(press(w,"look-dark")&&look->property("mode")=="dark"&&press(w,"look-auto")&&look->property("mode")=="auto","light or dark");auto *kept=look->property("kept").value<QObject*>();need(press(w,"look-still")&&kept->property("still").toBool()&&press(w,"look-still"),"no movement");
  // The keys.
  go(w,"set-keys");press(w,"keys-receipts");QTest::keyClick(w,Qt::Key_R);QTest::qWait(50);shot("set-keys-wrong");need(choicesOf->property("listening").toBool(),"a letter alone is not enough");
  QTest::keyClick(w,Qt::Key_2,Qt::ControlModifier);QTest::qWait(60);need(w->property("place")=="settings"&&choicesOf->property("listening").toBool(),"keys that are taken are refused, and do nothing else");
  QTest::keyClick(w,Qt::Key_R,Qt::ControlModifier);QTest::qWait(60);need(!choicesOf->property("listening").toBool(),"new keys");
  QTest::keyClick(w,Qt::Key_R,Qt::ControlModifier);QTest::qWait(60);need(w->property("place")=="receipts","and they work");QTest::keyClick(w,Qt::Key_1,Qt::ControlModifier);QTest::qWait(60);QTest::keyClick(w,Qt::Key_3,Qt::ControlModifier);QTest::qWait(60);need(w->property("place")=="access","the old ones do not");
  QTest::keyClick(w,Qt::Key_Slash,Qt::ControlModifier|Qt::ShiftModifier);QTest::qWait(60);need(w->property("place")=="settings"&&named(w->contentItem(),"keys-receipts"),"the shortcuts have a shortcut");
  press(w,"keys-run");QTest::keyClick(w,Qt::Key_Delete);QTest::qWait(60);QTest::keyClick(w,Qt::Key_2,Qt::ControlModifier);QTest::qWait(60);need(w->property("place")=="settings","an action without keys");need(press(w,"keysReset"),"all back");QTest::keyClick(w,Qt::Key_2,Qt::ControlModifier);QTest::qWait(60);need(w->property("place")=="run","and they work again");
  QTest::keyClick(w,Qt::Key_K,Qt::ControlModifier);QTest::qWait(120);need(w->property("place")=="receipts"&&named(w->contentItem(),"search")->hasActiveFocus(),"search");
  QTest::keyClick(w,Qt::Key_S,Qt::ControlModifier|Qt::ShiftModifier);QTest::qWait(120);shot("sure");need(!owner.stopped(),"the keys to stop everything ask once");go(w,"sureNo");need(!owner.stopped(),"and no means no");QTest::keyClick(w,Qt::Key_S,Qt::ControlModifier|Qt::ShiftModifier);go(w,"sureYes");need(owner.stopped(),"yes stops");
  // Counting.
  go(w,"go-settings");go(w,"set-privacy");need(tallyKept->property("stoppedAll").toInt()==1,"stopping is counted");need(press(w,"count")&&!tallyOf->property("on").toBool(),"counting can be switched off");
  const auto had=tallyKept->property("stopped");QMetaObject::invokeMethod(tallyOf,"add",Q_ARG(QVariant,"stopped"));need(tallyKept->property("stopped")==had,"and then nothing is counted");need(press(w,"countClear")&&tallyKept->property("stoppedAll").toInt()==0,"the numbers can be cleared");
  tallyKept->setProperty("counting","maybe");need(!tallyOf->property("on").toBool(),"an unclear setting means off");tallyKept->setProperty("counting","on");
  // AI.
  go(w,"set-ai");need(!named(w->contentItem(),"ai-server")->isEnabled(),"what is not saved can't be chosen");type(w,"aiAddressInput","https://ai.example.org");type(w,"aiTokenInput","wrong");go(w,"aiServerSave");shot("set-ai-wrong");
  type(w,"aiTokenInput","made-up");go(w,"aiServerSave");shot("set-ai-saved");need(text(w,"aiTokenInput").isEmpty(),"the token is gone from the page");need(press(w,"ai-server"),"it can be chosen");go(w,"aiServerRemove");need(!named(w->contentItem(),"ai-server")->isEnabled(),"and removed");
  // Support.
  go(w,"set-notes");need(press(w,"note-ended"),"a message can be chosen");go(w,"noteConnect");shot("set-notes-connected");
  go(w,"set-support");go(w,"help");shot("set-help");go(w,"supportBack");go(w,"write");type(w,"reportShort","It closes, mail me at someone@example.org");type(w,"reportLong","Open "+QDir::homePath()+"/x and wait.");shot("set-report");need(text(w,"reportWhole").contains("[email address]")&&text(w,"reportWhole").contains("~/x")&&!text(w,"reportWhole").contains("example.org"),"private things are taken out of the report");
 });
 // A second start remembers.
 with(seven.path(),false,[&](Owner&,QQuickWindow *w,QObject *look,auto){need(guideOf->property("done").toBool()&&!named(w->contentItem(),"guideNext"),"the guide does not come back");need(look->property("mode")=="auto","the look is remembered");});
 // A new start forgets what was only for one session.
 with(three.path(),false,[&](Owner &owner,QQuickWindow *w,QObject *look,auto shot){
  need(look->property("covered").toBool(),"covered again after a new start");
  QMetaObject::invokeMethod(look,"choose",Q_ARG(QVariant,"always"));
  const QString f=three.path()+"/state/receipts-ask.jsonl";fixture::write(f,fixture::read(f).left(60));owner.refresh();go(w,"go-receipts");shot("receipts-broken");
  need(owner.receiptState()=="broken","a cut log is seen");
 });
 screenFaults.removeDuplicates();
 for(const auto &f:std::as_const(screenFaults))fprintf(stderr,"FAULT %s\n",qPrintable(f));
 fprintf(stderr,"%lld faults\n",(long long)screenFaults.size());
 return screenFaults.isEmpty()?0:40;
}
