#include <QByteArray>
#include <QGuiApplication>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include "owner.h"
#ifdef COMMANDER_TEST_BUILD
#include "screens_test.h"
#endif
int main(int argc,char **argv){
#ifndef COMMANDER_TEST_BUILD
 // Only the test build has these. The installed app must not take anything for a switch.
 for(int i=1;i<argc;++i){const QByteArray arg(argv[i]);if(arg=="--screens-test"||arg=="--icon-test")return 64;}
#endif
 QGuiApplication app(argc,argv);
 app.setApplicationName("GoreeCloud Commander");app.setOrganizationName("GoreeCloud");
 // The desktop finds the menu entry and its icon by this name.
 app.setDesktopFileName("com.goreecloud.commander");
 app.setWindowIcon(QIcon(":/commander/com.goreecloud.commander.svg"));
#ifdef COMMANDER_TEST_BUILD
 if(app.arguments().contains("--icon-test"))return iconTest();
 if(app.arguments().contains("--screens-test"))return screensTest(app.arguments().last());
#endif
 Owner owner(Owner::usual());
 owner.refresh();
 QQmlApplicationEngine engine;
 engine.rootContext()->setContextProperty("owner",&owner);
 engine.loadFromModule("GoreeCloud.Commander","Main");
 if(engine.rootObjects().isEmpty())return 2;
 owner.watch();
 return app.exec();
}
