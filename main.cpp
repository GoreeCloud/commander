#include <QGuiApplication>
#include <QIcon>
#include <QByteArray>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#ifdef COMMANDER_TEST_BUILD
#include <QTimer>
#include <QQuickWindow>
#include <QQuickItem>
#include <QDebug>
#include <QTest>
#include <QImage>
#endif
#include "inventory.h"
#include "accesspreview.h"
#ifdef COMMANDER_TEST_BUILD
// The approved drawing: tile, second computer, its screen and the pointer, on its own 108 by 108 grid.
static bool iconDrawn(int size){
 const QImage image=QGuiApplication::windowIcon().pixmap(size,size).toImage();
 if(image.isNull()||image.width()<size)return false;
 const auto at=[&](double x,double y){return image.pixelColor(int(x*image.width()/108),int(y*image.height()/108)).name();};
 return at(20,25)=="#0e4a54"&&at(40,30)=="#f4fbfa"&&at(48,30)=="#0b3840"&&at(66.7,34.3)=="#ffc04d"&&image.pixelColor(0,0).alpha()==0;
}
#endif
int main(int argc,char **argv){
#ifndef COMMANDER_TEST_BUILD
 for(int i=1;i<argc;++i){
  const QByteArray arg(argv[i]);
  if(arg=="--self-test"||arg=="--access-preview-test"||arg=="--proposal-preview-test"||arg=="--icon-test")return 64;
 }
#endif
 QGuiApplication app(argc,argv);app.setApplicationName("GoreeCloud Commander");app.setOrganizationName("GoreeCloud");
 // The desktop finds the menu entry and its icon by this name.
 app.setDesktopFileName("com.goreecloud.commander");
 app.setWindowIcon(QIcon(":/commander/com.goreecloud.commander.svg"));
#ifdef COMMANDER_TEST_BUILD
 if(app.arguments().contains("--icon-test")){
  const bool named=QGuiApplication::desktopFileName()=="com.goreecloud.commander";
  const bool small=iconDrawn(48),large=iconDrawn(256);
  qInfo()<<"desktop name, icon at 48 and 256"<<named<<small<<large;
  return named&&small&&large?0:30;
 }
#endif
 Inventory inventory;AccessPreview accessPreview;QQmlApplicationEngine engine;
 engine.rootContext()->setContextProperty("accessPreview",&accessPreview);
 engine.rootContext()->setContextProperty("inventory",&inventory);
 engine.loadFromModule("GoreeCloud.Commander","Main");
 if(engine.rootObjects().isEmpty())return 2;
#ifdef COMMANDER_TEST_BUILD
 if(app.arguments().contains("--proposal-preview-test")){
  auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
  if(!window)return 20;
  auto *button=window->findChild<QQuickItem*>("aiAccessButton");
  if(!button)return 21;
  window->resize(320,640);
  button->forceActiveFocus();
  QTest::keyClick(window,Qt::Key_Space);
  QTimer::singleShot(150,&app,[&,window](){
   auto *dialog=window->findChild<QObject*>("aiAccessCenter");
   auto *scenario=window->findChild<QObject*>("previewScenario");
   auto *panel=window->findChild<QQuickItem*>("sampleProposalPanel");
   auto *ack=window->findChild<QQuickItem*>("acknowledgeSample");
   auto *state=window->findChild<QObject*>("sampleReviewState");
   if(!dialog||!scenario||!panel||!ack||!state||panel->isVisible()){app.exit(22);return;}
   scenario->setProperty("currentIndex",1);
   QTimer::singleShot(100,&app,[&,window,dialog,scenario,panel,ack,state](){
    if(!panel->isVisible()||!ack->isEnabled()||panel->width()>window->width()||!state->property("text").toString().contains("Awaiting")){app.exit(23);return;}
    ack->forceActiveFocus();QTest::keyClick(window,Qt::Key_Space);
    QTimer::singleShot(100,&app,[&,dialog,scenario,ack,state](){
     bool reviewed=dialog->property("acknowledged").toBool()&&!ack->isEnabled()&&state->property("text").toString().contains("nothing applied");
     scenario->setProperty("currentIndex",2);
     bool reset=!dialog->property("acknowledged").toBool();
     scenario->setProperty("currentIndex",1);
     dialog->setProperty("withdrawn",true);
     bool withdrawn=!ack->isEnabled()&&!dialog->property("acknowledged").toBool()&&state->property("text").toString().contains("blocked");
     qInfo()<<"synthetic proposal review, reset, withdrawal"<<reviewed<<reset<<withdrawn;
     app.exit(reviewed&&reset&&withdrawn?0:24);
    });
   });
  });
 }
 if(app.arguments().contains("--access-preview-test")){
  auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
  if(!window)return 10;
  auto *button=window->findChild<QQuickItem*>("aiAccessButton");
  if(!button)return 11;
  window->resize(320,640);
  button->forceActiveFocus();
  QTest::keyClick(window,Qt::Key_Space);
  QTimer::singleShot(150,&app,[&,window](){
   auto *dialog=window->findChild<QObject*>("aiAccessCenter");
   auto *outcome=window->findChild<QObject*>("previewOutcome");
   auto *withdraw=window->findChild<QQuickItem*>("withdrawPreview");
   if(!dialog||!outcome||!withdraw||!dialog->property("visible").toBool()||!outcome->property("text").toString().contains("synthetic records only")){app.exit(12);return;}
   withdraw->forceActiveFocus();
   QTest::keyClick(window,Qt::Key_Space);
   QTimer::singleShot(100,&app,[&,outcome](){
    bool ok=outcome->property("text").toString().contains("withdrawn");
    qInfo()<<"offline consent rehearsal keyboard check"<<ok;app.exit(ok?0:13);
   });
  });
 }
 if(app.arguments().contains("--self-test")){
  auto *window=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
  if(!window)return 4;
  auto *list=window->findChild<QQuickItem*>("inventoryList");
  auto *summary=window->findChild<QQuickItem*>("observationSummary");
  if(!list||!summary)return 5;
  window->resize(320,640);
  auto *demo=window->findChild<QQuickItem*>("demoButton");
  auto *clear=window->findChild<QQuickItem*>("clearButton");
  if(!demo||!clear)return 8;
  demo->forceActiveFocus();
  QTest::keyClick(window,Qt::Key_Space);
  QTimer::singleShot(250,&app,[&,window,list,clear,demo,summary](){
   const bool modelOk=demo->hasActiveFocus()&&inventory.total()==3&&list->property("count").toInt()==3&&list->width()>0&&list->width()<=window->width()&&list->height()>0;
   auto *row=list->property("currentItem").value<QQuickItem*>();
   const bool rowOk=row&&row->width()>0&&row->height()>20;
   const bool summaryOk=summary->property("text").toString().contains("Stale 1")&&summary->width()<=window->width();
   qInfo()<<"compact model/list/row/summary"<<modelOk<<rowOk<<summaryOk;
   if(!modelOk||!rowOk||!summaryOk){app.exit(6);return;}
   window->resize(1024,720);
   inventory.setFilter("Android","all");
   QTimer::singleShot(200,&app,[&,window,list,clear](){
    const bool filtered=list->property("count").toInt()==1&&list->width()<=window->width();
    clear->forceActiveFocus();
    QTest::keyClick(window,Qt::Key_Space);
    QTimer::singleShot(100,&app,[&,filtered,list,clear](){
     const bool cleared=clear->hasActiveFocus()&&inventory.total()==0&&list->property("count").toInt()==0;
     qInfo()<<"wide filter and clear"<<filtered<<cleared;app.exit(filtered&&cleared?0:7);
    });
   });
  });
 }
#endif
 return app.exec();
}
