      *> fails: output
       IDENTIFICATION DIVISION.
       PROGRAM-ID. STOCK.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 ITEM-NAME      PIC X(10).
       01 ITEM-COUNT     PIC 9(3).
       PROCEDURE DIVISION.
           MOVE "BOLT" TO ITEM-NAME
           MOVE 42 TO ITEM-COUNT
           DISPLAY "[" ITEM-NAME "] " ITEM-COUNT
           STOP RUN.
