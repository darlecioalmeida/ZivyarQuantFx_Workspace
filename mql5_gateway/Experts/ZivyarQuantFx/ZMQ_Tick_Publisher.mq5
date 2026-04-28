#property strict

#include <Zmq/Zmq.mqh>

input string InpBindEndpoint = "tcp://*:5555";
input string InpSymbol       = "";

Context *g_context = NULL;
Socket   *g_pub    = NULL;

bool Utf8StringToBytes(const string text, uchar &buffer[])
{
   int size = StringToCharArray(text, buffer, 0, WHOLE_ARRAY, CP_UTF8);
   if(size <= 1)
      return false;

   ArrayResize(buffer, size - 1);
   return true;
}

bool SendTickMessage(const string message)
{
   if(g_pub == NULL)
      return false;

   uchar bytes[];
   if(!Utf8StringToBytes(message, bytes))
      return false;

   return g_pub.send(bytes);
}

string EffectiveSymbol()
{
   if(StringLen(InpSymbol) > 0)
      return InpSymbol;

   return _Symbol;
}

bool BuildTickMessage(string &message)
{
   MqlTick tick;
   string symbol = EffectiveSymbol();

   if(!SymbolSelect(symbol, true))
      return false;

   if(!SymbolInfoTick(symbol, tick))
      return false;

   message = StringFormat("%s|%.10f|%.10f|%I64d|%I64d",
                          symbol,
                          tick.bid,
                          tick.ask,
                          (long)tick.volume,
                          (long)tick.time_msc);
   return true;
}

int OnInit()
{
   Print("ZMQ_Tick_Publisher: starting initialization");
   Print("ZMQ_Tick_Publisher: creating Context (new)");

   g_context = new Context();
   if(g_context == NULL)
   {
      Print("ZMQ_Tick_Publisher: failed to create Context");
      return INIT_FAILED;
   }

   Print("ZMQ_Tick_Publisher: creating PUB socket");
   g_pub = new Socket(*g_context, ZMQ_PUB);
   if(g_pub == NULL)
   {
      Print("ZMQ_Tick_Publisher: failed to create PUB socket");
      delete g_context;
      g_context = NULL;
      return INIT_FAILED;
   }

   Print("ZMQ_Tick_Publisher: binding to ", InpBindEndpoint);
   if(!g_pub.bind(InpBindEndpoint))
   {
      Print("ZMQ_Tick_Publisher: bind failed on ", InpBindEndpoint, " error=", Zmq::errorMessage());
      delete g_pub;
      g_pub = NULL;
      delete g_context;
      g_context = NULL;
      return INIT_FAILED;
   }

   Print("ZMQ_Tick_Publisher: bind OK endpoint=", InpBindEndpoint, " symbol=", EffectiveSymbol());
   return INIT_SUCCEEDED;
}

void OnDeinit(const int reason)
{
   if(g_pub != NULL)
   {
      delete g_pub;
      g_pub = NULL;
   }

   if(g_context != NULL)
   {
      delete g_context;
      g_context = NULL;
   }
}

void OnTick()
{
   string message;
   if(!BuildTickMessage(message))
      return;

   if(!SendTickMessage(message))
      Print("ZMQ_Tick_Publisher: failed to send tick ", message);
}
