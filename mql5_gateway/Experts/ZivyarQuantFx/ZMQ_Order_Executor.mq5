#property strict

#include <Zmq/Zmq.mqh>

input string InpBindEndpoint = "tcp://*:5556";
input long   InpMagicNumber   = 20260424;
input bool   InpDryRun        = false;
input bool   InpAutoCloseAfterTest = true;

Context *g_context = NULL;
Socket   *g_rep     = NULL;

string JsonExtractString(const string source, const string key)
{
   string token = "\"" + key + "\":\"";
   int start = StringFind(source, token);
   if(start < 0)
      return "";

   start += StringLen(token);
   int finish = StringFind(source, "\"", start);
   if(finish < 0 || finish <= start)
      return "";

   return StringSubstr(source, start, finish - start);
}

double JsonExtractDouble(const string source, const string key)
{
   string token = "\"" + key + "\":";
   int start = StringFind(source, token);
   if(start < 0)
      return 0.0;

   start += StringLen(token);
   int finish = start;
   while(finish < StringLen(source))
   {
      ushort code = StringGetCharacter(source, finish);
      if((code >= '0' && code <= '9') || code == '.' || code == '-')
         finish++;
      else
         break;
   }

   string numeric = StringSubstr(source, start, finish - start);
   return StringToDouble(numeric);
}

long JsonExtractLong(const string source, const string key)
{
   string token = "\"" + key + "\":";
   int start = StringFind(source, token);
   if(start < 0)
      return 0;

   start += StringLen(token);
   int finish = start;
   while(finish < StringLen(source))
   {
      ushort code = StringGetCharacter(source, finish);
      if((code >= '0' && code <= '9') || code == '-')
         finish++;
      else
         break;
   }

   string numeric = StringSubstr(source, start, finish - start);
   return (long)StringToInteger(numeric);
}

string JsonExtractAction(const string source)
{
   return JsonExtractString(source, "action");
}

bool JsonHasKey(const string source, const string key)
{
   string token = "\"" + key + "\":";
   return (StringFind(source, token) >= 0);
}

bool JsonExtractBool(const string source, const string key, const bool default_value)
{
   if(!JsonHasKey(source, key))
      return default_value;

   string token = "\"" + key + "\":";
   int start = StringFind(source, token);
   if(start < 0)
      return default_value;

   start += StringLen(token);
   int finish = start;
   while(finish < StringLen(source))
   {
      ushort code = StringGetCharacter(source, finish);
      if((code >= 'a' && code <= 'z') || (code >= 'A' && code <= 'Z'))
         finish++;
      else
         break;
   }

   string value = StringSubstr(source, start, finish - start);
   if(value == "true")
      return true;
   if(value == "false")
      return false;

   return default_value;
}

bool Utf8StringToBytes(const string text, uchar &buffer[])
{
   int size = StringToCharArray(text, buffer, 0, WHOLE_ARRAY, CP_UTF8);
   if(size <= 1)
      return false;

   ArrayResize(buffer, size - 1);
   return true;
}

bool GetClosedDealPnL(const ulong position_ticket, double &profit, double &commission, double &swap)
{
   profit = 0.0;
   commission = 0.0;
   swap = 0.0;

   datetime from_time = TimeCurrent() - 86400;
   datetime to_time = TimeCurrent() + 60;
   if(!HistorySelect(from_time, to_time))
      return false;

   bool found = false;
   int total = HistoryDealsTotal();
   for(int i = 0; i < total; i++)
   {
      ulong deal_ticket = HistoryDealGetTicket(i);
      if(deal_ticket == 0)
         continue;

      if((ulong)HistoryDealGetInteger(deal_ticket, DEAL_POSITION_ID) != position_ticket)
         continue;

      ENUM_DEAL_ENTRY entry = (ENUM_DEAL_ENTRY)HistoryDealGetInteger(deal_ticket, DEAL_ENTRY);
      if(entry != DEAL_ENTRY_OUT && entry != DEAL_ENTRY_OUT_BY)
         continue;

      profit += HistoryDealGetDouble(deal_ticket, DEAL_PROFIT);
      commission += HistoryDealGetDouble(deal_ticket, DEAL_COMMISSION);
      swap += HistoryDealGetDouble(deal_ticket, DEAL_SWAP);
      found = true;
   }

   return found;
}

bool CloseOpenPosition(const string symbol, const string action, string &close_reply, long &close_retcode, double &close_profit, double &close_commission, double &close_swap, double &close_net_profit)
{
   close_retcode = -1;
   close_profit = 0.0;
   close_commission = 0.0;
   close_swap = 0.0;
   close_net_profit = 0.0;

   if(!PositionSelect(symbol))
   {
      close_reply = "{\"close_status\":\"ERROR\",\"close_reason\":\"position_not_found\"}";
      return false;
   }

   ulong started_at = GetTickCount();
   ulong position_ticket = (ulong)PositionGetInteger(POSITION_TICKET);
   MqlTradeRequest request;
   MqlTradeResult   result;
   ZeroMemory(request);
   ZeroMemory(result);

   request.action = TRADE_ACTION_DEAL;
   request.symbol = symbol;
   request.volume = PositionGetDouble(POSITION_VOLUME);
   request.position = (ulong)PositionGetInteger(POSITION_TICKET);
   request.magic = InpMagicNumber;
   request.deviation = 20;
   request.type_time = ORDER_TIME_GTC;
   request.type_filling = ORDER_FILLING_FOK;

   if(action == "BUY")
   {
      request.type = ORDER_TYPE_SELL;
      request.price = SymbolInfoDouble(symbol, SYMBOL_BID);
   }
   else if(action == "SELL")
   {
      request.type = ORDER_TYPE_BUY;
      request.price = SymbolInfoDouble(symbol, SYMBOL_ASK);
   }
   else
   {
      close_reply = "{\"close_status\":\"ERROR\",\"close_reason\":\"invalid_action_for_close\"}";
      return false;
   }

   bool sent = OrderSend(request, result);
   close_retcode = result.retcode;
   if(!sent)
   {
      close_reply = StringFormat("{\"close_status\":\"ERROR\",\"close_reason\":\"order_send_failed\",\"close_retcode\":%d,\"close_latency_ms\":%I64d}",
                                 result.retcode,
                                 GetTickCount() - started_at);
      return false;
   }

   if(result.retcode != TRADE_RETCODE_DONE && result.retcode != TRADE_RETCODE_PLACED)
   {
      close_reply = StringFormat("{\"close_status\":\"ERROR\",\"close_reason\":\"trade_rejected\",\"close_retcode\":%d,\"close_latency_ms\":%I64d}",
                                 result.retcode,
                                 GetTickCount() - started_at);
      return false;
   }

   double realized_profit = 0.0;
   double realized_commission = 0.0;
   double realized_swap = 0.0;
   bool pnl_found = GetClosedDealPnL(position_ticket, realized_profit, realized_commission, realized_swap);
   if(pnl_found)
   {
      close_profit = realized_profit;
      close_commission = realized_commission;
      close_swap = realized_swap;
      close_net_profit = realized_profit + realized_commission + realized_swap;
   }

   if(pnl_found)
   {
      close_reply = StringFormat("{\"close_status\":\"OK\",\"close_ticket\":%I64d,\"close_retcode\":%d,\"close_latency_ms\":%I64d,\"close_profit\":%.2f,\"close_commission\":%.2f,\"close_swap\":%.2f,\"close_net_profit\":%.2f}",
                                 result.order,
                                 result.retcode,
                                 GetTickCount() - started_at,
                                 close_profit,
                                 close_commission,
                                 close_swap,
                                 close_net_profit);
   }
   else
   {
      close_reply = StringFormat("{\"close_status\":\"OK\",\"close_ticket\":%I64d,\"close_retcode\":%d,\"close_latency_ms\":%I64d,\"close_pnl_status\":\"UNKNOWN\"}",
                              result.order,
                              result.retcode,
                              GetTickCount() - started_at);
   }
   return true;
}

bool HasPendingRequest()
{
   if(g_rep == NULL)
      return false;

   PollItem items[1];
   g_rep.fillPollItem(items[0], ZMQ_POLLIN);
   return (Socket::poll(items, 0) > 0) && items[0].hasInput();
}

bool SendReply(const string reply)
{
   uchar bytes[];
   if(!Utf8StringToBytes(reply, bytes))
      return false;

   return g_rep.send(bytes);
}

bool ReceiveRequest(string &request)
{
   if(g_rep == NULL)
      return false;

   ZmqMsg message;
   if(!g_rep.recv(message, true))
      return false;

   request = message.getData();
   return (StringLen(request) > 0);
}

bool ExecuteMarketOrder(const string symbol, const string action, const double lots, const long magic, const bool dry_run, const bool auto_close_after_test, const double stop_loss, const double take_profit, string &reply)
{
   ulong started_at = GetTickCount();
   long trade_mode = AccountInfoInteger(ACCOUNT_TRADE_MODE);
   bool is_demo_account = (trade_mode == ACCOUNT_TRADE_MODE_DEMO);

   if(!SymbolSelect(symbol, true))
   {
      reply = StringFormat("{\"status\":\"ERROR\",\"reason\":\"symbol_select_failed\",\"latency_ms\":%I64d}", GetTickCount() - started_at);
      return false;
   }

   MqlTradeRequest request;
   MqlTradeResult   result;
   ZeroMemory(request);
   ZeroMemory(result);

   request.action = TRADE_ACTION_DEAL;
   request.symbol = symbol;
   request.volume = lots;
   request.magic = magic;
   request.deviation = 20;
   request.type_time = ORDER_TIME_GTC;
   request.type_filling = ORDER_FILLING_FOK;

   if(stop_loss > 0.0)
      request.sl = stop_loss;

   if(take_profit > 0.0)
      request.tp = take_profit;

   if(action == "BUY")
   {
      request.type = ORDER_TYPE_BUY;
      request.price = SymbolInfoDouble(symbol, SYMBOL_ASK);
   }
   else if(action == "SELL")
   {
      request.type = ORDER_TYPE_SELL;
      request.price = SymbolInfoDouble(symbol, SYMBOL_BID);
   }
   else if(action == "MODIFY")
   {
      if(!PositionSelect(symbol))
      {
         reply = StringFormat("{\"status\":\"ERROR\",\"reason\":\"position_not_found\",\"latency_ms\":%I64d}", GetTickCount() - started_at);
         return false;
      }
      request.action = TRADE_ACTION_SLTP;
      request.position = (ulong)PositionGetInteger(POSITION_TICKET);
      if(stop_loss <= 0.0) request.sl = PositionGetDouble(POSITION_SL);
      if(take_profit <= 0.0) request.tp = PositionGetDouble(POSITION_TP);
   }
   else
   {
      reply = StringFormat("{\"status\":\"ERROR\",\"reason\":\"invalid_action\",\"latency_ms\":%I64d}", GetTickCount() - started_at);
      return false;
   }

   if(dry_run)
   {
      reply = StringFormat("{\"status\":\"OK\",\"mode\":\"SIMULATED\",\"symbol\":\"%s\",\"action\":\"%s\",\"lots\":%.2f,\"ticket\":0,\"retcode\":0,\"latency_ms\":%I64d}",
                           symbol,
                           action,
                           lots,
                           GetTickCount() - started_at);
      return true;
   }

   bool sent = OrderSend(request, result);
   if(!sent)
   {
      reply = StringFormat("{\"status\":\"ERROR\",\"reason\":\"order_send_failed\",\"retcode\":%d,\"latency_ms\":%I64d}", result.retcode, GetTickCount() - started_at);
      return false;
   }

   if(result.retcode != TRADE_RETCODE_DONE && result.retcode != TRADE_RETCODE_PLACED)
   {
      reply = StringFormat("{\"status\":\"ERROR\",\"reason\":\"trade_rejected\",\"retcode\":%d,\"latency_ms\":%I64d}", result.retcode, GetTickCount() - started_at);
      return false;
   }

   string close_block = "";
   long close_retcode = -1;
   bool auto_close_done = false;
   double close_profit = 0.0;
   double close_commission = 0.0;
   double close_swap = 0.0;
   double close_net_profit = 0.0;

   if(is_demo_account && auto_close_after_test)
   {
      string close_reply;
      auto_close_done = CloseOpenPosition(symbol, action, close_reply, close_retcode, close_profit, close_commission, close_swap, close_net_profit);
      if(StringLen(close_reply) > 0)
         close_block = StringFormat(",\"auto_close\":%s,\"close_reply\":%s", (auto_close_done ? "true" : "false"), close_reply);
   }

   reply = StringFormat("{\"status\":\"OK\",\"mode\":\"%s\",\"symbol\":\"%s\",\"action\":\"%s\",\"lots\":%.2f,\"ticket\":%I64d,\"retcode\":%d,\"latency_ms\":%I64d,\"close_profit\":%.2f,\"close_commission\":%.2f,\"close_swap\":%.2f,\"close_net_profit\":%.2f%s}",
                        (is_demo_account ? "DEMO_EXECUTED" : "LIVE_EXECUTED"),
                        symbol,
                        action,
                        lots,
                        result.order,
                        result.retcode,
                        GetTickCount() - started_at,
                        close_profit,
                        close_commission,
                        close_swap,
                        close_net_profit,
                        close_block);
   return true;
}

void ProcessIncomingRequest()
{
   if(!HasPendingRequest())
      return;

   string request_json;
   if(!ReceiveRequest(request_json))
   {
      Print("ZMQ_Order_Executor: request poll hit, but recv failed");
      return;
   }

   Print("ZMQ_Order_Executor: received request ", request_json);

   string symbol = JsonExtractString(request_json, "symbol");
   string action = JsonExtractAction(request_json);
   double lots = JsonExtractDouble(request_json, "lots");
   long request_id = JsonExtractLong(request_json, "request_id");
   long client_ts_ms = JsonExtractLong(request_json, "client_ts_ms");
   bool dry_run = JsonExtractBool(request_json, "dry_run", InpDryRun);
   bool auto_close_after_test = JsonExtractBool(request_json, "auto_close_after_test", InpAutoCloseAfterTest);
   double stop_loss = JsonExtractDouble(request_json, "stop_loss");
   double take_profit = JsonExtractDouble(request_json, "take_profit");

   string reply;
   bool executed = ExecuteMarketOrder(symbol, action, lots, InpMagicNumber, dry_run, auto_close_after_test, stop_loss, take_profit, reply);
   if(!executed && StringLen(reply) == 0)
      reply = "{\"status\":\"ERROR\",\"reason\":\"unknown_failure\"}";

   if(StringFind(reply, "\"request_id\":") < 0)
      reply = StringSubstr(reply, 0, StringLen(reply) - 1) + StringFormat(",\"request_id\":%I64d,\"client_ts_ms\":%I64d}", request_id, client_ts_ms);

   if(SendReply(reply))
      Print("ZMQ_Order_Executor: reply sent ", reply);
   else
      Print("ZMQ_Order_Executor: failed to send reply ", reply);
}

int OnInit()
{
   Print("ZMQ_Order_Executor: starting initialization");
   Print("ZMQ_Order_Executor: creating Context (new)");
   g_context = new Context();
   if(g_context == NULL)
   {
      Print("ZMQ_Order_Executor: failed to create Context");
      return INIT_FAILED;
   }
   Print("ZMQ_Order_Executor: Context created");

   Print("ZMQ_Order_Executor: creating REP socket");
   g_rep = new Socket(*g_context, ZMQ_REP);
   if(g_rep == NULL)
   {
      Print("ZMQ_Order_Executor: failed to create REP socket");
      delete g_context;
      g_context = NULL;
      return INIT_FAILED;
   }
   Print("ZMQ_Order_Executor: REP socket created");

   Print("ZMQ_Order_Executor: binding to ", InpBindEndpoint);
   if(!g_rep.bind(InpBindEndpoint))
   {
      Print("ZMQ_Order_Executor: bind failed on ", InpBindEndpoint, " error=", Zmq::errorMessage());
      return INIT_FAILED;
   }
   Print("ZMQ_Order_Executor: bind call returned");

   string actual_endpoint;
   if(g_rep.getLastEndpoint(actual_endpoint))
      Print("ZMQ_Order_Executor: bind OK endpoint=", actual_endpoint);
   else
      Print("ZMQ_Order_Executor: bind OK, but last endpoint unavailable");

   EventSetTimer(1);
      Print("ZMQ_Order_Executor: timer armed, dry_run=", InpDryRun, " auto_close_after_test=", InpAutoCloseAfterTest, " account_trade_mode=", (int)AccountInfoInteger(ACCOUNT_TRADE_MODE));
   return INIT_SUCCEEDED;
}

void OnDeinit(const int reason)
{
   EventKillTimer();

   if(g_rep != NULL)
   {
      delete g_rep;
      g_rep = NULL;
   }

   if(g_context != NULL)
   {
      delete g_context;
      g_context = NULL;
   }
}

void OnTick()
{
}

void OnTimer()
{
   ProcessIncomingRequest();
}