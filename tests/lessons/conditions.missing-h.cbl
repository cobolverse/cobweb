      *> fails: output
       IDENTIFICATION DIVISION.
       PROGRAM-ID. ORDERS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 ORDER-STATUS   PIC X  VALUE "S".
          88 IS-SHIPPED  VALUE "S".
          88 IS-OPEN     VALUES "N" "P".
       PROCEDURE DIVISION.
           IF IS-SHIPPED
               DISPLAY "ON ITS WAY"
           ELSE
               IF IS-OPEN
                   DISPLAY "STILL HERE"
               ELSE
                   DISPLAY "UNKNOWN STATUS"
               END-IF
           END-IF
           STOP RUN.
